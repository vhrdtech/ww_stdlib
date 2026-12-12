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
use ww_boot_rom::ww_picoboot::image::family;
use ww_boot_rom::ww_picoboot::proto::{FLASH_BASE, REBOOT_DELAY, Reboot2};
use ww_boot_rom::ww_picoboot::usb::{self, NusbIo};
use ww_boot_rom::ww_picoboot::{Image, Picoboot, Stage};

use crate::rom::{self, PicobootRom, RP_SCAN};

#[derive(Subcommand)]
pub(crate) enum BootselCommand {
    /// List RP2040 / RP2350 boot ROMs in BOOTSEL mode
    List,

    /// Show the chip id of a BOOTSEL device (RP2350)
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

fn load(args: &FlashArgs) -> Result<Image> {
    let bytes =
        std::fs::read(&args.file).with_context(|| format!("reading {}", args.file.display()))?;
    let is_uf2 = args
        .file
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("uf2"));
    let image = if bytes.starts_with(ELF_MAGIC) {
        Image::from_elf(&bytes)?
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
        Image::from_uf2(&bytes, families)?
    } else {
        Image::from_bin(args.addr, bytes)?
    };
    Ok(image)
}

async fn flash(args: FlashArgs, selection: &Selection, serial: Option<String>) -> Result<()> {
    let image = load(&args)?;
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
    write(&mut pb, &image, &target.full_serial).await?;
    if args.no_reboot {
        return Ok(());
    }
    // as `picotool load -x`: boot the image just written
    pb.reboot2(Reboot2::FlashUpdate { base }, REBOOT_DELAY)
        .await?;
    drop(pb);
    if let Some(follow) = target.follow.filter(|_| args.follow) {
        rom::follow_back(
            &rom::RP_BOOTSEL,
            &follow,
            "waiting for",
            Duration::from_secs(12),
            &target.full_serial,
        )
        .await?;
    }
    Ok(())
}

/// Erases, writes and verifies `image`, with a bar of the stages.
async fn write(pb: &mut Picoboot<NusbIo>, image: &Image, full_serial: &str) -> Result<()> {
    let started = Instant::now();
    let bar = rom::stage_bar()?;
    pb.flash(image, &mut |stage: Stage, done: usize, total: usize| {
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
