//! The rework guard and the `FirmwareInfo` constants of `docs/ww_board_info.md` and `docs/ww_firmware_info.md`, on an
//! RP2350: the board checks its rework record before it starts anything. The pages include the marked sections;
//! `just check` builds it.
#![no_std]
#![no_main]

use panic_probe as _;
use wire_weaver::prelude::*;
use ww_firmware_info::{BUILD_ID_MAX_LEN, FirmwareSummary};

ww_defmt_logger::global_logger!(LOG, 256);

mod board {
    // --8<-- [start:table]
    use ww_board_info::{
        ReworkId,
        table::{ReworkDef, ReworkTable},
    };

    const REWORKS: ReworkTable = ReworkTable::new(
        &[
            ReworkDef::new(1, "analog buffer supply"),
            ReworkDef::new(5, "SD full swap"),
            ReworkDef::new(8, "SD short swap"),
        ],
        &[(ReworkId(5), ReworkId(8))], // can't both be applied
    );
    // --8<-- [end:table]

    use ww_board_info::ImageId;
    use ww_board_info::guard::Guard;
    use ww_board_info::image::Locator;
    use ww_settings::mapped::MappedFlash;
    use ww_si::Bytes;

    const REWORKS_B200A: ReworkTable = REWORKS;
    const NO_REWORKS: ReworkTable = ReworkTable::new(&[], &[]);
    /// The board's flash, bytes.
    const FLASH_SIZE: usize = 2048 * 1024;

    // --8<-- [start:record]
    const RECORD: Locator = Locator {
        flash_base: 0x1000_0000, // flash offset 0 in memory (RP2350 XIP)
        store_start: 0x7c000,
        store_len: Bytes::new(0x4000), // the settings store, as the flash driver counts
        page_size: Bytes::new(4096),
        word_size: Bytes::new(1),
        record_key: 1,
        revision_slot: 0,
        reworks_slot: 1,
        reworks_width: 4, // the board's own `board` group
        allowance_key: 2, // ww_rework_guard::AllowanceGroup
    };
    ww_board_info::image_reworks!(pub static IMAGE_REWORKS = RECORD, [
        ("B200", "A", REWORKS_B200A),
        ("B200", "B", NO_REWORKS),
    ]);
    // --8<-- [end:record]

    /// Why the board stops before it starts anything.
    #[derive(defmt::Format)]
    pub enum Code {
        UnknownRework,
        RecordUnreadable,
    }

    /// Blinks the code and enters the ROM bootloader.
    fn refuse(code: Code) -> ! {
        defmt::panic!("the board does not run: {}", code);
    }

    /// The first thing in `main`, on the board only: it reads the flash at its address.
    pub fn boot() {
        // --8<-- [start:guard]
        // ww_settings::mapped: no driver yet
        // SAFETY: the flash is mapped at this address and nothing writes it while the guard reads
        let flash = unsafe { MappedFlash::<1, 4096>::new(0x1000_0000, FLASH_SIZE) };
        let own = ImageId::from_build_id(ww_firmware_info::build_id()); // None without the build-id note
        let table = IMAGE_REWORKS.table().unwrap();
        match embassy_futures::block_on(ww_rework_guard::boot_check(&table, flash, "B200", own)) {
            Ok((Guard::Run | Guard::RunAllowed { .. }, _)) => {} // init the board, run
            Ok((Guard::Refuse { .. }, _)) => refuse(Code::UnknownRework), // blink, ROM bootloader
            Err(_) => refuse(Code::RecordUnreadable),
        }
        // --8<-- [end:guard]
    }
}

mod firmware {
    use super::*;

    /// bedrock's COMPACT record, as a build would embed it
    #[expect(
        dead_code,
        reason = "no link serves the constants here, so nothing reads them"
    )]
    const COMPACT_RECORD: &[u8] = b"\xB1\xD0record";

    struct Server;

    // --8<-- [start:consts]
    impl api_impl::DeviceConsts for Server {
        const FIRMWARE_FIRMWARE: FirmwareSummary<'static> = ww_firmware_info::firmware_summary!();

        fn firmware_build_id(&self) -> MaxLen<RefVec<'_, u8>, { BUILD_ID_MAX_LEN.get() as usize }> {
            MaxLen::new_unchecked(RefVec::new_bytes(ww_firmware_info::build_id()))
        }

        // bedrock's COMPACT record
        const FIRMWARE_BUILD_RECORD: MaxLen<RefVec<'static, u8>, 512> =
            MaxLen::new_unchecked(RefVec::new_bytes(COMPACT_RECORD));
    }
    // --8<-- [end:consts]

    pub mod api_impl {
        wire_weaver::ww_codegen!(
            book_api :: Device for super::Server,
            server = true, no_alloc = true, use_async = false,
            const_model = "BUILD_ID=fn",
        );
    }
}

#[embassy_executor::main]
async fn main(_spawner: embassy_executor::Spawner) {
    board::boot();
    let _p = embassy_rp::init(Default::default());
    loop {
        embassy_time::Timer::after_millis(1000).await;
    }
}
