//! First flash of an STM32G0B1 on the simulated board: the option byte rules, and every step interrupted.

use ww_boot_rom::sim::{FACTORY_OPTR, Fault, Running, SimG0Board};
use ww_boot_rom::stm32g0::{
    Boot0Pin, Error, FLASH_START, check_chip, read_option_bytes, use_boot0_pin, write_image,
};
use ww_stm32_dfu::sim::SimStm32Dfu;
use ww_stm32_dfu::{Dfuse, Image, Stage};

const UID: [u32; 3] = [0x0100_0000, 0xABCD_0000, 0x0000_0002];
const NBOOT_SEL: u32 = 1 << 24;
/// More than one page and more than one transfer, not a whole number of doublewords.
const IMAGE_BYTES: usize = 5_003;

fn firmware(seed: u8) -> Vec<u8> {
    (0..IMAGE_BYTES).map(|i| (i % 251) as u8 ^ seed).collect()
}

fn image(bytes: &[u8]) -> Image {
    Image::from_bin(FLASH_START, bytes.to_vec()).expect("the image fits the flash")
}

/// The whole first flash as a tool does it.
async fn first_flash(board: &SimG0Board, bytes: &[u8]) -> Result<Boot0Pin, Error> {
    let mut dfu = Dfuse::new(board.clone())?;
    check_chip(&mut dfu).await?;
    write_image(&mut dfu, &image(bytes), &mut ()).await?;
    let boot0 = use_boot0_pin(&mut dfu).await?;
    if boot0 == Boot0Pin::AlreadySet {
        dfu.leave(FLASH_START).await?;
    }
    Ok(boot0)
}

fn assert_flashed(board: &SimG0Board, bytes: &[u8]) {
    assert_eq!(board.running(), Running::Flash);
    assert!(board.rom().memory(FLASH_START, bytes.len()) == bytes);
}

#[tokio::test]
async fn blank_board_ends_in_the_firmware_with_a_working_boot0_button() {
    let board = SimG0Board::blank(UID);
    let before = board.options();
    let bytes = firmware(0);
    assert_eq!(
        first_flash(&board, &bytes).await.unwrap(),
        Boot0Pin::Written
    );
    assert_flashed(&board, &bytes);

    // one bit and its complement, nothing else
    assert_eq!(board.optr(), FACTORY_OPTR & !NBOOT_SEL);
    let changed: Vec<_> = before
        .iter()
        .zip(board.options())
        .enumerate()
        .filter(|(_, (a, b))| **a != *b)
        .map(|(i, (a, b))| (i, a ^ b))
        .collect();
    assert_eq!(changed, [(3, 1), (7, 1)]);
    assert_eq!(board.option_writes(), 1);

    board.press_boot0(true);
    board.power_cycle();
    assert_eq!(board.running(), Running::Bootloader);
    board.press_boot0(false);
    board.power_cycle();
    assert_eq!(board.running(), Running::Flash);
}

#[tokio::test]
async fn options_that_are_right_are_not_written() {
    let board = SimG0Board::blank(UID);
    board.set_optr(FACTORY_OPTR & !NBOOT_SEL);
    let bytes = firmware(0);
    assert_eq!(
        first_flash(&board, &bytes).await.unwrap(),
        Boot0Pin::AlreadySet
    );
    assert_flashed(&board, &bytes);
    assert_eq!(board.option_writes(), 0);
}

#[tokio::test]
async fn every_other_option_bit_stays_as_read() {
    // brown-out reset on, watchdogs in hardware, nBOOT0 = 0
    let optr = FACTORY_OPTR & !(1 << 26) & !(0b11 << 16) | 1 << 8;
    let board = SimG0Board::blank(UID);
    board.set_optr(optr);
    first_flash(&board, &firmware(0)).await.unwrap();
    assert_eq!(board.optr(), optr & !NBOOT_SEL);
}

#[tokio::test]
async fn protected_chip_is_refused_untouched() {
    let board = SimG0Board::blank(UID);
    board.set_optr(FACTORY_OPTR & !0xFF | 0xBB);
    let err = first_flash(&board, &firmware(0)).await.unwrap_err();
    assert!(matches!(err, Error::ReadProtected), "{err}");
    assert_eq!(board.option_writes(), 0);
    assert_eq!(board.rom().erased(), []);
}

#[tokio::test]
async fn other_chips_are_refused_untouched() {
    // an H72x by its memory
    let other = SimStm32Dfu::h72x(UID);
    let err = check_chip(&mut Dfuse::new(other).unwrap())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::OtherChip(_)), "{err}");

    // an STM32L4 with the same memory map and bootloader id by its factory options
    let board = SimG0Board::blank(UID);
    board.set_optr(0xFFEF_F8AA);
    let err = first_flash(&board, &firmware(0)).await.unwrap_err();
    assert!(matches!(err, Error::OtherChip(_)), "{err}");
    assert_eq!(board.option_writes(), 0);
    assert_eq!(board.rom().erased(), []);
}

#[tokio::test]
async fn empty_flash_keeps_its_options() {
    let board = SimG0Board::blank(UID);
    let mut dfu = Dfuse::new(board.clone()).unwrap();
    let err = use_boot0_pin(&mut dfu).await.unwrap_err();
    assert!(matches!(err, Error::NoFirmware), "{err}");
    assert_eq!(board.option_writes(), 0);
}

#[tokio::test]
async fn image_that_does_not_verify_leaves_an_empty_flash() {
    for at in [FLASH_START + 3, FLASH_START + 3000] {
        let board = SimG0Board::blank(UID);
        board.rom().corrupt_on_write(at);
        let err = first_flash(&board, &firmware(0)).await.unwrap_err();
        assert!(
            matches!(
                err,
                Error::Dfu(ww_stm32_dfu::Error::Verify { addr, .. }) if addr == at
            ),
            "{err}"
        );
        assert_eq!(board.option_writes(), 0);
        board.power_cycle();
        assert_eq!(board.running(), Running::Bootloader);
    }
}

#[tokio::test]
async fn progress_ends_with_the_verify() {
    let board = SimG0Board::blank(UID);
    let mut dfu = Dfuse::new(board).unwrap();
    let mut stages = vec![];
    write_image(
        &mut dfu,
        &image(&firmware(0)),
        &mut |stage: Stage, done, total| {
            if done == total {
                stages.push(stage);
            }
        },
    )
    .await
    .unwrap();
    assert_eq!(stages, [Stage::Erase, Stage::Write, Stage::Verify]);
}

/// The bootloader may stay after the option write: then the options are read there, and count from the next power-on.
#[tokio::test]
async fn bootloader_that_stays_after_the_option_write() {
    let board = SimG0Board::blank(UID);
    board.stay_after_option_write();
    assert_eq!(
        first_flash(&board, &firmware(0)).await.unwrap(),
        Boot0Pin::Written
    );
    assert_eq!(board.running(), Running::Bootloader);
    let mut dfu = Dfuse::new(board.clone()).unwrap();
    assert!(read_option_bytes(&mut dfu).await.unwrap().boot0_from_pin());
    dfu.leave(FLASH_START).await.unwrap();
    assert_eq!(board.running(), Running::Flash);
}

/// How many requests an undisturbed first flash of `start()` takes.
async fn requests_of_a_run(start: impl Fn() -> SimG0Board, bytes: &[u8]) -> usize {
    let board = start();
    let before = board.requests();
    first_flash(&board, bytes)
        .await
        .expect("an undisturbed first flash");
    board.requests() - before
}

/// `fault` at every request of the first flash of `start()`; `recover` is what a person does next. The board then
/// either runs the whole new image or takes a first flash from the beginning, and its options are written once.
async fn interrupt_every_step(start: fn() -> SimG0Board, fault: Fault, recover: fn(&SimG0Board)) {
    let bytes = firmware(7);
    let requests = requests_of_a_run(start, &bytes).await;
    assert!(requests > 40, "{requests} requests");
    for at in 0..requests {
        let board = start();
        board.fail_at(at, fault);
        let interrupted = first_flash(&board, &bytes).await;
        recover(&board);
        match board.running() {
            Running::Bootloader => {
                let writes = board.option_writes();
                if let Err(e) = first_flash(&board, &bytes).await {
                    // the link was lost between the option write and the status request that starts it: the first
                    // request of the next run starts it, and the chip resets into the firmware
                    assert_eq!(fault, Fault::LinkLost, "again after request {at}: {e}");
                    assert_eq!(board.option_writes(), writes + 1, "after request {at}: {e}");
                }
            }
            // interrupted between the verified image and the option write: the firmware runs, the bit comes later
            Running::Flash if board.option_writes() == 0 => {
                assert_flashed(&board, &bytes);
                board.enter_bootloader();
                let mut dfu = Dfuse::new(board.clone()).expect("the bootloader opens");
                let boot0 = use_boot0_pin(&mut dfu)
                    .await
                    .expect("the option bytes are written");
                assert_eq!(boot0, Boot0Pin::Written, "after request {at}");
            }
            Running::Flash => {}
            other => panic!("{other:?} after request {at}: {interrupted:?}"),
        }
        assert_flashed(&board, &bytes);
        assert_eq!(board.optr(), FACTORY_OPTR & !NBOOT_SEL);
        assert_eq!(board.option_writes(), 1, "after request {at}");
    }
}

#[tokio::test]
async fn power_cut_at_every_step_of_a_blank_board() {
    let start = || SimG0Board::blank(UID);
    interrupt_every_step(start, Fault::PowerCut, SimG0Board::power_cycle).await;
}

#[tokio::test]
async fn lost_link_at_every_step_of_a_blank_board() {
    let start = || SimG0Board::blank(UID);
    interrupt_every_step(start, Fault::LinkLost, SimG0Board::link_back).await;
}

/// A board that runs an older firmware, in the bootloader because that firmware went there.
#[tokio::test]
async fn power_cut_at_every_step_over_an_older_firmware() {
    let bytes = firmware(7);
    let start = || {
        let board = SimG0Board::blank(UID);
        board.rom().preload(FLASH_START, &firmware(1));
        board.power_cycle();
        assert_eq!(board.running(), Running::Flash);
        board.enter_bootloader();
        board
    };
    let requests = requests_of_a_run(start, &bytes).await;
    for at in 0..requests {
        let board = start();
        board.fail_at(at, Fault::PowerCut);
        _ = first_flash(&board, &bytes).await;
        board.power_cycle();
        match board.running() {
            // the old or the new firmware, whole: both can go to the bootloader
            Running::Flash => {
                let flash = board.rom().memory(FLASH_START, IMAGE_BYTES);
                assert!(flash == bytes || flash == firmware(1), "after request {at}");
                board.enter_bootloader();
            }
            Running::Bootloader => {}
            other => panic!("{other:?} after request {at}"),
        }
        first_flash(&board, &bytes).await.unwrap();
        assert_flashed(&board, &bytes);
        assert_eq!(board.option_writes(), 1);
    }
}

/// The one step nothing protects (RM0444 3.4.2, ES0548 2.2.9): the host sent a single write and does not try again.
#[tokio::test]
async fn power_cut_inside_the_option_write_locks_the_chip() {
    let board = SimG0Board::blank(UID);
    board.lose_power_in_option_write();
    assert_eq!(
        first_flash(&board, &firmware(0)).await.unwrap(),
        Boot0Pin::Written
    );
    board.power_cycle();
    assert_eq!(board.running(), Running::Locked);
    assert_eq!(board.option_writes(), 1);
}
