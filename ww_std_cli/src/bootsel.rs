//! `ww dfu rp`: RP2040 / RP2350 boot ROMs in BOOTSEL mode, over PICOBOOT (`ww_picoboot`), and following a device
//! into BOOTSEL and back (CLT-21).

use crate::rework_check::{ReworkCheckArgs, Titles, in_rom};
use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand, ValueEnum, ValueHint};
use console::style;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wire_weaver_cli::device::Selection;
use wire_weaver_cli::untrusted::escape;
use wire_weaver_client::{ClientMeta, DynClient};
use ww_boot_rom::ab::{self, Layout, Placement, PlanError};
use ww_boot_rom::ww_picoboot::image::family;
use ww_boot_rom::ww_picoboot::proto::{FLASH_BASE, REBOOT_DELAY, Reboot2};
use ww_boot_rom::ww_picoboot::usb::{self, NusbIo};
use ww_boot_rom::ww_picoboot::{Image, Picoboot, Stage};
use ww_dfu::BootState;

use crate::dfu_client::Dfu;

use crate::rom::{self, PicobootRom, RP_SCAN};

#[derive(Subcommand)]
pub(crate) enum BootselCommand {
    /// List RP2040 / RP2350 boot ROMs in BOOTSEL mode
    List,

    /// Show the chip id of a BOOTSEL device (RP2350) and why it is in BOOTSEL, from the boot ROM's record of the last boot
    Info,

    /// Write a UF2 file, an ELF file or a binary into flash, verify it and reboot
    ///
    /// The device is chosen with --serial (part of it is enough when only one matches), or the only one connected.
    /// Given the serial of a running WireWeaver device (part of it is enough), the board's reworks are checked
    /// against the image first, then the device is rebooted into BOOTSEL (`ww_dfu::BootControl::reboot(Updater)`) and
    /// waited for (--wait, 10 s by default); --follow waits for the firmware to come back. When the image lacks a
    /// rework applied on the board, it is written only if you agree (or --allow-unknown-reworks names those numbers):
    /// the allowance is stored for the image first. A device already in BOOTSEL can't be checked: give its full
    /// serial number with --wait to wait for it.
    ///
    /// An RP2350 with a partition table gets the image in the partition that did not boot (A/B), booted with
    /// `FLASH_UPDATE`; a try-before-you-buy image runs on trial, and --follow confirms it once it is back. An ELF
    /// brings its own table (section `.rp_partition_table`): when it differs from the board's, nothing is written
    /// unless --write-table.
    ///
    /// Example: ww dfu rp flash target/thumbv8m.main-none-eabihf/release/app --wait 10 --follow -s E661640843522C2F
    Flash(FlashArgs),

    /// Reboot a BOOTSEL device (RP2350)
    Reboot {
        /// Into BOOTSEL again instead of the image in flash
        #[arg(long)]
        bootsel: bool,
    },
}

#[derive(Args)]
pub(crate) struct FlashArgs {
    /// UF2 file, ELF file (detected by its magic bytes, any extension), or a raw binary (any other extension)
    /// written at --addr
    #[arg(value_hint = ValueHint::FilePath)]
    file: PathBuf,

    /// Flash address of a raw binary
    #[arg(long, default_value = "0x10000000", value_parser = rom::parse_addr)]
    addr: u32,

    /// UF2 family to take blocks of
    #[arg(long, value_enum, default_value_t = Family::Rp2350)]
    family: Family,

    /// Wait this many seconds for the BOOTSEL device with the --serial to appear (10 after rebooting a running device)
    #[arg(long, value_name = "SECONDS", value_parser = crate::duration_in(std::time::Duration::from_secs))]
    wait: Option<std::time::Duration>,

    /// After the reboot, wait for a WireWeaver device with the same serial number and show it
    #[arg(long)]
    follow: bool,

    /// Do not reboot after writing
    #[arg(long, conflicts_with = "follow")]
    no_reboot: bool,

    /// Write the ELF's partition table when the board's differs: the image goes into its B partition, the table to
    /// the start of flash (an ELF without a table removes the board's)
    #[arg(long)]
    write_table: bool,

    #[command(flatten)]
    reworks: ReworkCheckArgs,
}

#[derive(Copy, Clone, ValueEnum)]
pub(crate) enum Family {
    /// RP2350, ARM secure, ARM non-secure or RISC-V
    Rp2350,
    Rp2040,
    /// Every block meant for flash
    Any,
}

pub(crate) async fn bootsel(cmd: BootselCommand, selection: &Selection) -> Result<()> {
    let serial = selection
        .settings
        .iter()
        .find(|s| s.key == "serial")
        .map(|s| s.value.clone());
    match cmd {
        BootselCommand::List => {
            rom::print_devices(usb::list().await?, "No BOOTSEL devices found");
            Ok(())
        }
        BootselCommand::Info => {
            let mut pb = open(serial.as_deref()).await?;
            let id = pb.chip_id().await?;
            println!("chip id: {id:016X}");
            // an RP2040 has no boot info: the chip id alone
            if let Ok(info) = pb.boot_info().await {
                println!("in BOOTSEL: {}", ab::bootsel_reason(&info));
            }
            Ok(())
        }
        BootselCommand::Flash(args) => flash(args, selection, serial).await,
        BootselCommand::Reboot { bootsel } => {
            let mut pb = open(serial.as_deref()).await?;
            let to = if bootsel {
                Reboot2::Bootsel
            } else {
                Reboot2::Normal
            };
            pb.reboot2(to, REBOOT_DELAY).await?;
            Ok(())
        }
    }
}

/// The BOOTSEL device whose serial number contains `serial`, or the only one.
async fn find(serial: Option<&str>) -> Result<nusb::DeviceInfo> {
    let devices = usb::list().await?;
    let matching: Vec<_> = devices
        .into_iter()
        .filter(|d| {
            serial.is_none_or(|s| {
                d.serial_number()
                    .is_some_and(|ds| ds.to_lowercase().contains(&s.to_lowercase()))
            })
        })
        .collect();
    match matching.len() {
        1 => Ok(matching.into_iter().next().expect("one device matches")),
        0 => Err(anyhow!(
            "no BOOTSEL device{} found, run 'ww dfu rp list'",
            serial
                .map(|s| format!(" with serial {s}"))
                .unwrap_or_default()
        )),
        n => Err(anyhow!(
            "{n} BOOTSEL devices match, choose one with --serial: {}",
            matching
                .iter()
                .map(|d| escape(d.serial_number().unwrap_or("?")))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

async fn open(serial: Option<&str>) -> Result<Picoboot<NusbIo>> {
    let info = find(serial).await?;
    crate::rom::open_picoboot(&info).await
}

/// ELF magic (`\x7fELF`): detected by content, not extension — unlike pico-sdk's `.elf`, other toolchains name
/// their ELF output `.axf` or leave it without an extension.
const ELF_MAGIC: &[u8] = &[0x7f, b'E', b'L', b'F'];

/// The image and where it belongs: an ELF by its own partition table (or none), a UF2 where the boot ROM puts it,
/// a raw binary at --addr.
fn load(args: &FlashArgs) -> Result<(Image, Layout)> {
    let bytes =
        std::fs::read(&args.file).with_context(|| format!("reading {}", args.file.display()))?;
    let is_uf2 = args
        .file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("uf2"));
    let image = if bytes.starts_with(ELF_MAGIC) {
        (Image::from_elf(&bytes)?, Layout::from_elf(&bytes)?)
    } else if is_uf2 {
        let families: &[u32] = match args.family {
            Family::Rp2350 => &[
                family::RP2350_ARM_S,
                family::RP2350_ARM_NS,
                family::RP2350_RISCV,
                family::ABSOLUTE,
            ],
            Family::Rp2040 => &[family::RP2040],
            Family::Any => &[],
        };
        (Image::from_uf2(&bytes, families)?, Layout::AsBootRom)
    } else {
        (Image::from_bin(args.addr, bytes)?, Layout::Absolute)
    };
    Ok(image)
}

async fn flash(args: FlashArgs, selection: &Selection, serial: Option<String>) -> Result<()> {
    let (image, layout) = load(&args)?;
    rom::need_serial(serial.as_deref(), args.wait, args.follow)?;
    let base = image.segments.first().map(|s| s.addr).unwrap_or(FLASH_BASE);
    eprintln!(
        "{} {} bytes in {} segment(s) from {:#010x}",
        style("image").bold(),
        image.len(),
        image.segments.len(),
        base
    );
    let contents: Vec<u8> = image
        .segments
        .iter()
        .flat_map(|s| s.data.iter().copied())
        .collect();
    let target = rom::find_target(
        &rom::RP_BOOTSEL,
        selection,
        serial.as_deref(),
        (args.wait, args.follow),
        find,
    )
    .await?;
    let mut pb = crate::rom::open_picoboot(&target.info).await?;
    // the board's reworks against the image, the allowance stored or cleared: before anything of the image
    check_reworks(&mut pb, &contents, &args.reworks, &target.titles).await?;
    let plan = ab::plan(&mut pb, &image, &layout, args.write_table)
        .await
        .map_err(|e| match e {
            PlanError::TableDiffers { .. } => anyhow!(
                "{e}; nothing written: --write-table writes the image's table, and the board's partitions with it"
            ),
            e => e.into(),
        })?;
    if let Some(placement) = placement_text(&plan.placement) {
        eprintln!("{} {placement}", style("into").bold());
    }
    write(&mut pb, &plan, &target.full_serial).await?;
    if args.no_reboot {
        return Ok(());
    }
    // as `picotool load -x`: boot the image just written; in a partition the boot ROM prefers it, on trial for a
    // try-before-you-buy image
    pb.reboot2(Reboot2::FlashUpdate { base: plan.boot }, REBOOT_DELAY)
        .await?;
    drop(pb);
    let Some(follow) = target.follow.filter(|_| args.follow) else {
        if plan.in_partition() {
            eprintln!(
                "{} a try-before-you-buy image runs on trial: it has to buy itself (or `ww dfu confirm`) within \
                 about 15 s, or the board goes back to the previous image",
                style("note").yellow().bold()
            );
        }
        return Ok(());
    };
    let back = rom::follow_back(
        &rom::RP_BOOTSEL,
        &follow,
        "waiting for",
        Duration::from_secs(12),
        &target.full_serial,
    )
    .await
    .map_err(|e| {
        if plan.in_partition() {
            e.context(
                "a try-before-you-buy image that does not buy itself gives way to the previous image after about \
                 17 s",
            )
        } else {
            e
        }
    })?;
    if back.is_some() && plan.in_partition() {
        confirm_trial(selection).await?;
    }
    Ok(())
}

/// The placement in words, `None` for a plain write without a partition table.
fn placement_text(placement: &Placement) -> Option<String> {
    match placement {
        Placement::Absolute => None,
        Placement::Partition { number, start } => Some(format!(
            "partition {number} at {start:#x} (the one that did not boot)"
        )),
        Placement::NewTable { number, start } => Some(format!(
            "partition {number} at {start:#x} of the image's partition table, written to the start of flash"
        )),
        Placement::NoTable => {
            Some("the start of flash; the board's partition table is removed".into())
        }
    }
}

/// Confirms the image the device runs if it runs on trial (`ww_dfu::BootControl`), and says what it runs.
async fn confirm_trial(selection: &Selection) -> Result<()> {
    let meta = ClientMeta::new();
    let exclusive =
        wire_weaver_cli::plugin::take_exclusive(selection, &meta, "ww dfu rp flash").await?;
    let r = async {
        // udev can grant access a moment after the firmware shows up
        let device = ww_boot_rom::open_retrying(
            async || {
                DynClient::from_config(
                    selection
                        .client_config()
                        .traits_only()
                        .client_meta(meta.clone()),
                )
                .connect()
                .await
            },
            ww_boot_rom::Timeouts::default().open,
        )
        .await?;
        let dfu = Dfu::new(&device);
        let state = dfu.boot.boot_state().call().await?;
        let r = if state == BootState::Trial {
            dfu.boot
                .confirm()
                .call()
                .await
                .map_err(|e| anyhow!("confirming the trial image: {e:?}"))
                .map(|()| "confirmed".to_owned())
        } else {
            Ok(format!("boot state {state:?}"))
        };
        _ = device.disconnect().asynch().await;
        r
    }
    .await;
    if let Some(exclusive) = exclusive
        && let Err(e) = exclusive.release().await
    {
        eprintln!("{} {e:#}", style("note").yellow());
    }
    match r {
        Ok(text) => {
            eprintln!("{} {text}", style("✔").green());
            Ok(())
        }
        Err(e) => {
            // a firmware without ww_dfu has nothing to confirm
            eprintln!(
                "{} could not read or confirm its boot state: {e:#}",
                style("note").yellow().bold()
            );
            Ok(())
        }
    }
}

/// Erases, writes and verifies the planned image, with a bar of the stages, then the plan's erases and table.
async fn write(pb: &mut Picoboot<NusbIo>, plan: &ab::Plan, full_serial: &str) -> Result<()> {
    let started = Instant::now();
    let bar = rom::stage_bar()?;
    ab::apply(pb, plan, &mut |stage: Stage, done: usize, total: usize| {
        rom::show_stage(&bar, stage_name(stage), done as u64, total as u64);
    })
    .await?;
    bar.finish_and_clear();
    eprintln!(
        "{} {}: written and verified in {:.1?}",
        style("✔").green(),
        escape(full_serial),
        started.elapsed()
    );
    Ok(())
}

/// The bar's name of `stage`.
fn stage_name(stage: Stage) -> &'static str {
    match stage {
        Stage::Erase => "erase",
        Stage::Write => "write",
        Stage::Verify => "verify",
    }
}

/// The rework check through PICOBOOT (TOOL-29).
async fn check_reworks(
    pb: &mut Picoboot<NusbIo>,
    contents: &[u8],
    args: &ReworkCheckArgs,
    titles: &Titles,
) -> Result<()> {
    pb.exclusive_access(true, false).await?;
    pb.exit_xip().await?;
    let r = in_rom(
        &mut PicobootRom(pb),
        FLASH_BASE,
        RP_SCAN,
        contents,
        args,
        titles,
    )
    .await;
    pb.exclusive_access(false, false).await?;
    r
}
