//! Where an image goes on an RP2350 with a partition table (datasheet 5.9.4), and why a board sits in BOOTSEL.
//!
//! A/B partitions, the boot ROM's choice of the partition an update goes to, a board's table replaced by its
//! firmware's own. [plan] decides from the board's table (`GET_INFO` over PICOBOOT) and the image's [Layout]; [apply] writes the
//! plan; the caller reboots into [`Plan::boot`] with `FLASH_UPDATE`, so the boot ROM prefers the partition just written
//! and runs a try-before-you-buy image on trial.

use ww_picoboot::image::family;
use ww_picoboot::partition::{BootInfo, PartitionTable, Uf2Target, boot_type};
use ww_picoboot::proto::{FLASH_BASE, FLASH_SECTOR_SIZE};
use ww_picoboot::{Image, Picoboot, PicobootIo, Progress};

/// Where an image belongs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    /// At its own addresses, whatever the board's table: a raw binary written at an address given for it.
    Absolute,
    /// Where the boot ROM puts a UF2 dragged onto its drive: into the partition [`Picoboot::uf2_target`] names on a
    /// board with a partition table, at its own addresses on one without.
    AsBootRom,
    /// A firmware that brings its own partition table (an ELF with one, [`Layout::from_elf`]), or none: the board's
    /// table must be the same, or the firmware's replaces it only when asked.
    Table(Option<FirmwareTable>),
}

/// A firmware's partition table: as the boot ROM reads it, and the block written at flash offset 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirmwareTable {
    pub table: PartitionTable,
    pub block: Vec<u8>,
}

impl Layout {
    /// The layout of an ELF firmware: its partition table from the section
    /// [`ww_picoboot::image::PARTITION_TABLE_SECTION`], or none.
    pub fn from_elf(bytes: &[u8]) -> Result<Self, ww_picoboot::Error> {
        let table = match Image::partition_table_from_elf(bytes)? {
            Some(block) => Some(FirmwareTable {
                table: PartitionTable::from_block(&block)?,
                block,
            }),
            None => None,
        };
        Ok(Self::Table(table))
    }
}

/// Where [plan] puts the image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    /// At its own addresses, as without a partition table.
    Absolute,
    /// Into partition `number` of the board's table, which starts at flash offset `start`.
    Partition { number: u8, start: u32 },
    /// Into partition `number` of the firmware's table, which replaces the board's (or the board had none).
    NewTable { number: u8, start: u32 },
    /// At its own addresses, the board's table removed: a firmware without one.
    NoTable,
}

/// What [apply] writes, in order: the image, an erase of the first sector at each of `erase` (flash offsets: images
/// the boot ROM must no longer choose), the table block at flash offset 0.
#[derive(Clone, Debug)]
pub struct Plan {
    pub placement: Placement,
    pub image: Image,
    pub erase: Vec<u32>,
    pub table: Option<Vec<u8>>,
    /// The flash address to reboot into with `FLASH_UPDATE`.
    pub boot: u32,
}

impl Plan {
    /// Whether the image runs from a partition: a try-before-you-buy image runs on trial after the reboot.
    pub fn in_partition(&self) -> bool {
        matches!(
            self.placement,
            Placement::Partition { .. } | Placement::NewTable { .. }
        )
    }
}

/// Why [plan] stopped.
#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    /// The board's partition table and the firmware's differ; the firmware's replaces it only when asked.
    #[error("the board's partition table differs from the image's (board: {}, image: {})", describe(.board.as_ref()), describe(.image.as_ref()))]
    TableDiffers {
        board: Option<PartitionTable>,
        image: Option<PartitionTable>,
    },
    /// The table has no partition for an RP2350 Arm image.
    #[error("no partition takes an RP2350 Arm image ({0:?})")]
    NoTarget(Uf2Target),
    /// The image doesn't fit the partition, or isn't linked to run from one.
    #[error("{0}")]
    Image(String),
    #[error(transparent)]
    Picoboot(#[from] ww_picoboot::Error),
}

/// A table in one line: its partitions' offsets and sizes.
pub fn describe(table: Option<&PartitionTable>) -> String {
    match table {
        None => "no partition table".into(),
        Some(t) => t
            .partitions
            .iter()
            .enumerate()
            .map(|(n, p)| {
                let ab = p
                    .a_partition()
                    .map(|a| format!(" (B of {a})"))
                    .unwrap_or_default();
                format!("{n}: {:#x}+{:#x}{ab}", p.start(), p.size())
            })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// The board's partition table; `None` without one, and from a boot ROM that refuses the question (RP2040).
pub async fn board_table<I: PicobootIo>(
    pb: &mut Picoboot<I>,
) -> Result<Option<PartitionTable>, ww_picoboot::Error> {
    match pb.partition_table().await {
        Ok(table) => Ok(table),
        Err(ww_picoboot::Error::Command { status, .. }) => {
            tracing::debug!("no partition table from the boot ROM: {status}");
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Where `image` goes on the board behind `pb`, from the board's table and the image's `layout`.
///
/// A table that differs is replaced only with `replace_table`: the image goes into the B partition of the firmware's table (the
/// old firmware at the start of flash stays bootable until the table is written over it last); a firmware without a
/// table goes to its own addresses and the board's partitions' first sectors are erased.
pub async fn plan<I: PicobootIo>(
    pb: &mut Picoboot<I>,
    image: &Image,
    layout: &Layout,
    replace_table: bool,
) -> Result<Plan, PlanError> {
    let absolute = |placement| Plan {
        placement,
        image: image.clone(),
        erase: vec![],
        table: None,
        boot: first_addr(image),
    };
    let firmware = match layout {
        Layout::Absolute => return Ok(absolute(Placement::Absolute)),
        Layout::AsBootRom => {
            return match board_table(pb).await? {
                None => Ok(absolute(Placement::Absolute)),
                Some(_) => into_target(pb, image).await,
            };
        }
        Layout::Table(firmware) => firmware.as_ref(),
    };
    let board = board_table(pb).await?;
    match (board, firmware) {
        (None, None) => Ok(absolute(Placement::Absolute)),
        (Some(board), Some(fw)) if board.same_partitions(&fw.table) => into_target(pb, image).await,
        (board, firmware) if !replace_table => Err(PlanError::TableDiffers {
            board,
            image: firmware.map(|f| f.table.clone()),
        }),
        (board, Some(fw)) => {
            let number = new_target(&fw.table).ok_or(PlanError::NoTarget(Uf2Target::None))?;
            let p = fw.table.partitions[number as usize];
            let moved = into_partition(image, p.start(), p.size())?;
            // every other image the boot ROM could choose: the other partitions of the new table and of the old
            let target = p.start()..p.start() + p.size();
            let mut erase: Vec<u32> = fw
                .table
                .partitions
                .iter()
                .chain(board.iter().flat_map(|b| &b.partitions))
                .map(|q| q.start())
                .filter(|s| *s != 0 && !target.contains(s))
                .collect();
            erase.sort_unstable();
            erase.dedup();
            Ok(Plan {
                placement: Placement::NewTable {
                    number,
                    start: p.start(),
                },
                image: moved,
                erase,
                table: Some(fw.block.clone()),
                boot: FLASH_BASE + p.start(),
            })
        }
        (Some(board), None) => {
            let touched: Vec<u32> = image
                .sectors()
                .iter()
                .map(|s| s.addr - FLASH_BASE)
                .collect();
            let erase = board
                .partitions
                .iter()
                .map(|p| p.start())
                .filter(|s| !touched.contains(s))
                .collect();
            Ok(Plan {
                erase,
                ..absolute(Placement::NoTable)
            })
        }
    }
}

/// The plan for the partition the boot ROM names for an RP2350 Arm image: in an A/B pair, the one that did not
/// boot.
async fn into_target<I: PicobootIo>(
    pb: &mut Picoboot<I>,
    image: &Image,
) -> Result<Plan, PlanError> {
    match pb.uf2_target(family::RP2350_ARM_S).await? {
        Uf2Target::Partition(number, p) => Ok(Plan {
            placement: Placement::Partition {
                number,
                start: p.start(),
            },
            image: into_partition(image, p.start(), p.size())?,
            erase: vec![],
            table: None,
            boot: FLASH_BASE + p.start(),
        }),
        other => Err(PlanError::NoTarget(other)),
    }
}

/// The partition of a new table to write first: the B of the first A/B pair (the old firmware at the start of flash
/// overlaps A), else the first that takes an RP2350 Arm image.
fn new_target(table: &PartitionTable) -> Option<u8> {
    let parts = &table.partitions;
    parts
        .iter()
        .position(|p| p.a_partition().is_some())
        .or_else(|| {
            parts
                .iter()
                .position(|p| p.flags & ww_picoboot::partition::flag::ACCEPTS_RP2350_ARM_S != 0)
        })
        .map(|n| n as u8)
}

/// `image`, linked to run at [`FLASH_BASE`] as a partition does, moved to the partition at `start`.
fn into_partition(image: &Image, start: u32, size: u32) -> Result<Image, PlanError> {
    if first_addr(image) != FLASH_BASE {
        return Err(PlanError::Image(format!(
            "the image starts at {:#010x}: an image for a partition is linked at {FLASH_BASE:#010x}, where the boot \
             ROM maps the partition it runs",
            first_addr(image)
        )));
    }
    image
        .clone()
        .into_partition(start, size)
        .map_err(|e| PlanError::Image(e.to_string()))
}

fn first_addr(image: &Image) -> u32 {
    image.segments.first().map_or(FLASH_BASE, |s| s.addr)
}

/// Write `plan`: the image (erased, written, verified, with `progress`), the erases, the table. Does not reboot.
pub async fn apply<I: PicobootIo>(
    pb: &mut Picoboot<I>,
    plan: &Plan,
    progress: &mut impl Progress,
) -> Result<(), ww_picoboot::Error> {
    pb.flash(&plan.image, progress).await?;
    for offset in &plan.erase {
        let erased = Image::from_bin(FLASH_BASE + offset, vec![0xff; FLASH_SECTOR_SIZE])?;
        pb.flash(&erased, &mut ()).await?;
    }
    if let Some(block) = &plan.table {
        pb.flash(&Image::from_bin(FLASH_BASE, block.clone())?, &mut ())
            .await?;
    }
    Ok(())
}

/// What firmware built on `embedded_bedrock` (`bedrock_rom_boot::rp::BootselReason`) puts into the `p1` of its reboot
/// into BOOTSEL, which the boot ROM keeps in `BOOT_INFO`.
const REASON_ASKED: u32 = 0xb007_5e01;
const REASON_RESCUE: u32 = 0xb007_5e02;
const REASON_KEY: u32 = 0xb007_5e03;

/// Why a board is in BOOTSEL, as far as its boot ROM's record of the last boot tells: the reason a firmware gave
/// in its reboot, or the possible causes when it gave none.
pub fn bootsel_reason(info: &BootInfo) -> String {
    let base = info.boot_type & !boot_type::CHAINED;
    if base == boot_type::BOOTSEL {
        match info.reboot_params[1] {
            REASON_RESCUE => {
                return "its firmware rebooted into BOOTSEL after repeated crashes or watchdog resets".into();
            }
            REASON_KEY => {
                return "a key was held when it started (its firmware's BOOTSEL key)".into();
            }
            REASON_ASKED => return "its firmware was asked to reboot into BOOTSEL".into(),
            _ => {}
        }
    }
    let kind = match base {
        boot_type::NORMAL => "a normal boot",
        boot_type::BOOTSEL => "a reboot into BOOTSEL",
        boot_type::RAM_IMAGE => "a RAM image",
        boot_type::FLASH_UPDATE => "a flash update boot",
        _ => "an unknown boot type",
    };
    format!(
        "no reason recorded (last boot: {kind}, partition {}, diagnostic {:#010x}): the boot ROM found no image to \
         boot, or the firmware rebooted into BOOTSEL itself (a rework it doesn't know, a crash rescue or a key \
         without a recorded reason)",
        info.partition, info.diagnostic
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ww_picoboot::partition::{PERMISSIONS, boot_info_flag};
    use ww_picoboot::sim::SimRp2350;

    const ALL: u32 = PERMISSIONS;

    fn block(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// The A/B table of a 4 MiB board: A at 0x2000 and B, 0x1fb000 each.
    fn ab_block() -> Vec<u8> {
        block(&[
            0xffff_ded3,
            0x8200_060a,
            ALL,
            ALL | 0x1fc << 13 | 2,
            ALL | 0x20400,
            ALL | 0x3f7 << 13 | 0x1fd,
            ALL | 0x20402,
            0x6ff,
            0,
            0xab12_3579,
        ])
    }

    /// The same, B one sector shorter.
    fn other_block() -> Vec<u8> {
        let mut words = ab_block();
        words[20..24].copy_from_slice(&(ALL | 0x3f6 << 13 | 0x1fd).to_le_bytes());
        words
    }

    fn table(block: &[u8]) -> Layout {
        Layout::Table(Some(FirmwareTable {
            table: PartitionTable::from_block(block).unwrap(),
            block: block.to_vec(),
        }))
    }

    async fn board(with_table: Option<&[u8]>) -> (SimRp2350, Picoboot<SimRp2350>) {
        let sim = SimRp2350::new(0x1234, 4 * 1024 * 1024);
        if let Some(block) = with_table {
            sim.preload(FLASH_BASE, block);
        }
        sim.reset();
        let pb = Picoboot::new(sim.clone()).await.unwrap();
        (sim, pb)
    }

    fn image() -> Image {
        Image::from_bin(FLASH_BASE, vec![0x5a; 10_000]).unwrap()
    }

    #[tokio::test]
    async fn no_table_anywhere_writes_as_before() {
        let (_sim, mut pb) = board(None).await;
        for layout in [Layout::Absolute, Layout::AsBootRom, Layout::Table(None)] {
            let plan = plan(&mut pb, &image(), &layout, false).await.unwrap();
            assert_eq!(plan.placement, Placement::Absolute);
            assert_eq!(plan.image, image());
            assert_eq!(plan.boot, FLASH_BASE);
            assert!(plan.erase.is_empty() && plan.table.is_none());
        }
    }

    #[tokio::test]
    async fn same_table_writes_the_partition_that_did_not_boot() {
        let (sim, mut pb) = board(Some(&ab_block())).await;
        let mut info = BootInfo {
            tbyb_and_update: 0,
            partition: 0,
            boot_type: boot_type::NORMAL,
            diagnostic_partition: -1,
            diagnostic: 0,
            reboot_params: [0, 0],
        };
        sim.set_boot_info(info);
        let plan = plan(&mut pb, &image(), &table(&ab_block()), false)
            .await
            .unwrap();
        assert_eq!(
            plan.placement,
            Placement::Partition {
                number: 1,
                start: 0x1f_d000
            }
        );
        assert_eq!(plan.boot, FLASH_BASE + 0x1f_d000);
        assert_eq!(plan.image.segments[0].addr, FLASH_BASE + 0x1f_d000);
        assert!(plan.in_partition());

        info.partition = 1;
        info.tbyb_and_update = boot_info_flag::BUY_PENDING;
        sim.set_boot_info(info);
        let as_uf2 = super::plan(&mut pb, &image(), &Layout::AsBootRom, false)
            .await
            .unwrap();
        assert_eq!(
            as_uf2.placement,
            Placement::Partition {
                number: 0,
                start: 0x2000
            }
        );

        apply(&mut pb, &as_uf2, &mut ()).await.unwrap();
        assert_eq!(sim.flash(FLASH_BASE + 0x2000, 4), [0x5a; 4]);
        assert_eq!(sim.flash(FLASH_BASE, 40), ab_block(), "the table stays");
    }

    #[tokio::test]
    async fn a_raw_binary_at_an_address_ignores_the_table() {
        let (_sim, mut pb) = board(Some(&ab_block())).await;
        let bin = Image::from_bin(FLASH_BASE + 0x40_000, vec![1; 100]).unwrap();
        let plan = plan(&mut pb, &bin, &Layout::Absolute, false).await.unwrap();
        assert_eq!(plan.placement, Placement::Absolute);
        assert_eq!(plan.boot, FLASH_BASE + 0x40_000);
    }

    #[tokio::test]
    async fn a_differing_table_stops_unless_asked() {
        for (on_board, layout) in [
            (None, table(&ab_block())),
            (Some(ab_block()), table(&other_block())),
            (Some(ab_block()), Layout::Table(None)),
        ] {
            let (_sim, mut pb) = board(on_board.as_deref()).await;
            let err = plan(&mut pb, &image(), &layout, false).await.unwrap_err();
            assert!(matches!(err, PlanError::TableDiffers { .. }), "{err}");
            assert!(err.to_string().contains("differs"), "{err}");
        }
    }

    /// A board without a table, and its old firmware at the start of flash, gets the firmware's table: the image
    /// goes into B, A's first sector is erased, the table is written last, the boot goes to B.
    #[tokio::test]
    async fn the_firmware_table_replaces_none() {
        let (sim, mut pb) = board(None).await;
        sim.preload(FLASH_BASE, &vec![0x11; 0x4_0000]);
        let plan = plan(&mut pb, &image(), &table(&ab_block()), true)
            .await
            .unwrap();
        assert_eq!(
            plan.placement,
            Placement::NewTable {
                number: 1,
                start: 0x1f_d000
            }
        );
        assert_eq!(plan.erase, [0x2000]);
        assert_eq!(plan.boot, FLASH_BASE + 0x1f_d000);
        apply(&mut pb, &plan, &mut ()).await.unwrap();
        assert_eq!(sim.flash(FLASH_BASE + 0x1f_d000, 4), [0x5a; 4]);
        assert_eq!(sim.flash(FLASH_BASE + 0x2000, 4096), vec![0xff; 4096]);
        assert_eq!(sim.flash(FLASH_BASE, 40), ab_block());
        assert_eq!(
            sim.flash(FLASH_BASE + 0x3000, 4),
            [0x11; 4],
            "the rest of the old firmware is left"
        );

        // the boot ROM loads the new table when it boots
        sim.reset();
        let mut pb = Picoboot::new(sim.clone()).await.unwrap();
        let back = board_table(&mut pb).await.unwrap().unwrap();
        assert!(back.same_partitions(&PartitionTable::from_block(&ab_block()).unwrap()));
    }

    #[tokio::test]
    async fn a_firmware_without_a_table_removes_it_when_asked() {
        let (sim, mut pb) = board(Some(&ab_block())).await;
        let plan = plan(&mut pb, &image(), &Layout::Table(None), true)
            .await
            .unwrap();
        assert_eq!(plan.placement, Placement::NoTable);
        assert_eq!(
            plan.erase,
            [0x1f_d000],
            "A's first sector is under the image"
        );
        apply(&mut pb, &plan, &mut ()).await.unwrap();
        assert_eq!(sim.flash(FLASH_BASE, 4), [0x5a; 4]);
        sim.reset();
        let mut pb = Picoboot::new(sim.clone()).await.unwrap();
        assert_eq!(board_table(&mut pb).await.unwrap(), None);
    }

    #[tokio::test]
    async fn an_image_not_linked_for_a_partition_is_refused() {
        let (_sim, mut pb) = board(Some(&ab_block())).await;
        let linked_for_a = Image::from_bin(FLASH_BASE + 0x2000, vec![1; 100]).unwrap();
        let err = plan(&mut pb, &linked_for_a, &table(&ab_block()), false)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("linked at 0x10000000"), "{err}");
        let too_big = Image::from_bin(FLASH_BASE, vec![1; 0x1f_c000]).unwrap();
        let err = plan(&mut pb, &too_big, &table(&ab_block()), false)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("past the"), "{err}");
    }

    #[test]
    fn reasons() {
        let mut info = BootInfo {
            tbyb_and_update: 0,
            partition: 0,
            boot_type: boot_type::BOOTSEL,
            diagnostic_partition: -1,
            diagnostic: 0,
            reboot_params: [0, REASON_RESCUE],
        };
        assert!(bootsel_reason(&info).contains("repeated crashes"));
        info.reboot_params[1] = REASON_KEY;
        assert!(bootsel_reason(&info).contains("key was held"));
        info.reboot_params[1] = REASON_ASKED;
        assert!(bootsel_reason(&info).contains("asked"));
        info.reboot_params[1] = 0;
        assert!(bootsel_reason(&info).contains("no reason recorded"));
        info.boot_type = boot_type::NORMAL;
        info.reboot_params[1] = REASON_RESCUE;
        assert!(
            bootsel_reason(&info).contains("last boot: a normal boot"),
            "{}",
            bootsel_reason(&info)
        );
    }

    #[test]
    fn describe_a_table() {
        let t = PartitionTable::from_block(&ab_block()).unwrap();
        assert_eq!(
            describe(Some(&t)),
            "0: 0x2000+0x1fb000, 1: 0x1fd000+0x1fb000 (B of 0)"
        );
        assert_eq!(describe(None), "no partition table");
    }
}
