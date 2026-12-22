//! A simulated STM32G0B1 board as seen from its USB plug: the system bootloader of [`SimStm32Dfu`] with the option
//! bytes, the chip's choice of what to boot, power cuts and lost links. For tests of [`crate::stm32g0`] and of the
//! tools on top of it.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ww_stm32_dfu::proto::{
    CMD_SET_ADDRESS, DFU_ABORT, DFU_CLRSTATUS, DFU_DNLOAD, DFU_GETSTATUS, DFU_UPLOAD, DfuStatus,
    FIRST_DATA_BLOCK, State, Status,
};
use ww_stm32_dfu::sim::SimStm32Dfu;
use ww_stm32_dfu::{DfuIo, IoError};

use crate::stm32g0::{
    BOOTLOADER_ID, BOOTLOADER_ID_ADDR, DOUBLEWORD_BYTES, FLASH_START, OPTION_BYTES_LEN,
    OPTION_BYTES_START,
};

/// The interface string of a real G0C1 bootloader, the same for each of its three alternate settings.
pub const G0B1_LAYOUT: &str = "@Internal Flash   /0x08000000/256*02Kg";
/// `FLASH_OPTR` from the factory (RM0444 3.7.8).
pub const FACTORY_OPTR: u32 = 0xFFFF_FEAA;

const TRANSFER_BYTES: usize = 1024;
const NBOOT_SEL: u32 = 1 << 24;

/// What the chip is doing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Running {
    /// The system bootloader, over USB.
    Bootloader,
    /// Whatever is in the flash.
    Flash,
    /// It booted an empty flash: nothing on USB until the next power cycle.
    Crashed,
    /// The option bytes were torn: readout protection on, no way back (ES0548 2.2.9).
    Locked,
    /// No power.
    Off,
}

/// What goes wrong at a request, see [`SimG0Board::fail_at`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The board loses power, the request does not arrive.
    PowerCut,
    /// The host loses the device, which stays powered in the state it was in.
    LinkLost,
}

/// The simulated board, a cheap handle: clones are the same board.
#[derive(Clone)]
pub struct SimG0Board {
    rom: SimStm32Dfu,
    chip: Arc<Mutex<Chip>>,
}

struct Chip {
    options: [u8; OPTION_BYTES_LEN],
    /// `FLASH_OPTR` as loaded at the last power-on or option load.
    loaded_optr: u32,
    /// The chip's EMPTY flag: only a power-on or an option load looks at the flash, the bootloader clears it.
    is_empty: bool,
    boot0_pressed: bool,
    running: Running,
    is_linked: bool,
    address: u32,
    option_write: Option<Vec<u8>>,
    option_writes: usize,
    error: Option<DfuStatus>,
    requests: usize,
    fault: Option<(usize, Fault)>,
    loses_power_in_option_write: bool,
    resets_after_option_write: bool,
}

/// What the chip does with a request before the plain bootloader sees it.
enum Answer<T> {
    Done(Result<T, IoError>),
    Forward,
}

impl SimG0Board {
    /// A board as it comes from assembly: flash empty, factory option bytes, powered, in its bootloader.
    pub fn blank(uid: [u32; 3]) -> Self {
        let board = Self {
            rom: SimStm32Dfu::with_layout(G0B1_LAYOUT, uid, TRANSFER_BYTES, DOUBLEWORD_BYTES),
            chip: Arc::new(Mutex::new(Chip {
                options: options_with(FACTORY_OPTR),
                loaded_optr: FACTORY_OPTR,
                is_empty: true,
                boot0_pressed: false,
                running: Running::Off,
                is_linked: true,
                address: FLASH_START,
                option_write: None,
                option_writes: 0,
                error: None,
                requests: 0,
                fault: None,
                loses_power_in_option_write: false,
                resets_after_option_write: true,
            })),
        };
        board.power_cycle();
        board
    }

    /// Poison is ignored: a test that panicked with the lock held has failed already.
    fn chip(&self) -> MutexGuard<'_, Chip> {
        self.chip.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The flash and the serial number.
    pub fn rom(&self) -> &SimStm32Dfu {
        &self.rom
    }

    pub fn running(&self) -> Running {
        self.chip().running
    }

    /// `FLASH_OPTR` in the option bytes.
    pub fn optr(&self) -> u32 {
        let o = self.chip().options;
        u32::from_le_bytes([o[0], o[1], o[2], o[3]])
    }

    /// The whole option block.
    pub fn options(&self) -> [u8; OPTION_BYTES_LEN] {
        self.chip().options
    }

    /// Puts `optr` into the option bytes, as a probe would, and loads it.
    pub fn set_optr(&self, optr: u32) {
        self.chip().options = options_with(optr);
        self.power_cycle();
    }

    /// How many option writes the chip carried out.
    pub fn option_writes(&self) -> usize {
        self.chip().option_writes
    }

    /// Requests the bootloader has seen.
    pub fn requests(&self) -> usize {
        self.chip().requests
    }

    /// `fault` happens instead of the request after the next `requests` ones.
    pub fn fail_at(&self, requests: usize, fault: Fault) {
        let mut chip = self.chip();
        chip.fault = Some((chip.requests + requests, fault));
    }

    /// The next option write is torn by a power cut: the case nothing on the host can undo.
    pub fn lose_power_in_option_write(&self) {
        self.chip().loses_power_in_option_write = true;
    }

    /// The bootloader stays after an option write instead of resetting the chip (AN3156 Figure 7 leaves it open).
    pub fn stay_after_option_write(&self) {
        self.chip().resets_after_option_write = false;
    }

    /// Hold or release the BOOT0 button.
    pub fn press_boot0(&self, pressed: bool) {
        self.chip().boot0_pressed = pressed;
    }

    /// Unplug and plug: loads the options, looks whether the flash is empty and boots.
    pub fn power_cycle(&self) {
        let mut chip = self.chip();
        chip.is_linked = true;
        chip.fault = None;
        self.load_options(&mut chip);
    }

    /// The host finds the device again, which went nowhere.
    pub fn link_back(&self) {
        let mut chip = self.chip();
        chip.is_linked = true;
        chip.fault = None;
    }

    /// The firmware jumps into the bootloader (`reboot(Updater)`).
    pub fn enter_bootloader(&self) {
        self.boot(&mut self.chip(), true);
    }

    fn load_options(&self, chip: &mut Chip) {
        if chip.running == Running::Locked {
            return;
        }
        let o = &chip.options;
        chip.loaded_optr = u32::from_le_bytes([o[0], o[1], o[2], o[3]]);
        chip.is_empty = self.is_flash_empty();
        let from_pin = chip.loaded_optr & NBOOT_SEL == 0;
        let to_bootloader = chip.is_empty || (from_pin && chip.boot0_pressed);
        self.boot(chip, to_bootloader);
    }

    fn boot(&self, chip: &mut Chip, to_bootloader: bool) {
        chip.option_write = None;
        chip.error = None;
        self.rom.reset();
        chip.running = if to_bootloader {
            chip.is_empty = false;
            Running::Bootloader
        } else if self.is_flash_empty() {
            Running::Crashed
        } else {
            Running::Flash
        };
    }

    fn is_flash_empty(&self) -> bool {
        self.rom
            .memory(FLASH_START, DOUBLEWORD_BYTES)
            .iter()
            .all(|b| *b == 0xFF)
    }

    /// Counts the request, or lets the planned fault happen.
    fn arrive(&self, chip: &mut Chip) -> Result<(), IoError> {
        if chip.running != Running::Bootloader || !chip.is_linked {
            return Err(IoError::Disconnected);
        }
        if let Some((at, fault)) = chip.fault
            && chip.requests >= at
        {
            match fault {
                Fault::PowerCut => chip.running = Running::Off,
                Fault::LinkLost => chip.is_linked = false,
            }
            return Err(IoError::Disconnected);
        }
        chip.requests += 1;
        Ok(())
    }

    fn program_options(&self, chip: &mut Chip, block: &[u8]) {
        chip.option_writes += 1;
        if chip.loses_power_in_option_write {
            chip.running = Running::Locked;
            return;
        }
        chip.options.copy_from_slice(block);
        // the hardware computes the complement
        for i in 0..4 {
            chip.options[4 + i] = !chip.options[i];
        }
        if chip.resets_after_option_write {
            self.load_options(chip);
        }
    }

    fn on_out(&self, request: u8, value: u16, data: &[u8]) -> Answer<()> {
        let mut chip = self.chip();
        if let Err(e) = self.arrive(&mut chip) {
            return Answer::Done(Err(e));
        }
        match request {
            DFU_CLRSTATUS if chip.error.take().is_some() => Answer::Done(Ok(())),
            DFU_ABORT if chip.option_write.take().is_some() => Answer::Done(Ok(())),
            _ if chip.error.is_some() => Answer::Done(Err(IoError::Stall)),
            DFU_DNLOAD if value == 0 && data.first() == Some(&CMD_SET_ADDRESS) => {
                let address = data
                    .get(1..5)
                    .and_then(|a| a.try_into().ok())
                    .map(u32::from_le_bytes);
                chip.address = address.unwrap_or(chip.address);
                // the plain bootloader knows the flash only: any address of its own keeps its state machine going
                Answer::Forward
            }
            DFU_DNLOAD if value >= FIRST_DATA_BLOCK => {
                if chip.is_protected() {
                    chip.error = Some(DfuStatus::Vendor);
                    Answer::Done(Ok(()))
                } else if chip.address != OPTION_BYTES_START {
                    Answer::Forward
                } else {
                    if value == FIRST_DATA_BLOCK && data.len() == OPTION_BYTES_LEN {
                        chip.option_write = Some(data.to_vec());
                    } else {
                        chip.error = Some(DfuStatus::Target);
                    }
                    Answer::Done(Ok(()))
                }
            }
            _ => Answer::Forward,
        }
    }

    fn on_in(&self, request: u8, value: u16, len: usize) -> Answer<Vec<u8>> {
        let mut chip = self.chip();
        if let Err(e) = self.arrive(&mut chip) {
            return Answer::Done(Err(e));
        }
        match request {
            DFU_GETSTATUS => {
                let status = if let Some(status) = chip.error {
                    (status, State::Error)
                } else if let Some(block) = chip.option_write.take() {
                    self.program_options(&mut chip, &block);
                    (DfuStatus::Ok, State::DnBusy)
                } else {
                    return Answer::Forward;
                };
                let status = Status {
                    status: status.0,
                    poll_timeout_ms: 0,
                    state: status.1,
                };
                Answer::Done(Ok(status.to_bytes().to_vec()))
            }
            DFU_UPLOAD if value >= FIRST_DATA_BLOCK => {
                if chip.is_protected() {
                    chip.error = Some(DfuStatus::Vendor);
                    return Answer::Done(Err(IoError::Stall));
                }
                match chip.address {
                    OPTION_BYTES_START => {
                        Answer::Done(Ok(chip.options[..len.min(OPTION_BYTES_LEN)].to_vec()))
                    }
                    BOOTLOADER_ID_ADDR => Answer::Done(Ok(vec![BOOTLOADER_ID, 0])),
                    _ => Answer::Forward,
                }
            }
            _ => Answer::Forward,
        }
    }
}

impl Chip {
    fn is_protected(&self) -> bool {
        self.loaded_optr.to_le_bytes()[0] != 0xAA
    }
}

/// An option block with `optr`, the other options at their factory values.
fn options_with(optr: u32) -> [u8; OPTION_BYTES_LEN] {
    let mut block = [0xFF; OPTION_BYTES_LEN];
    block[..4].copy_from_slice(&optr.to_le_bytes());
    block[4..8].copy_from_slice(&(!optr).to_le_bytes());
    // the write protection areas, start after end: none
    for at in [0x18, 0x20, 0x48, 0x50] {
        block[at..at + 8].copy_from_slice(&[0xFF, 0xFF, 0, 0xFF, 0, 0, 0xFF, 0]);
    }
    block
}

impl DfuIo for SimG0Board {
    async fn control_out(&mut self, request: u8, value: u16, data: &[u8]) -> Result<(), IoError> {
        match self.on_out(request, value, data) {
            Answer::Done(answer) => answer,
            Answer::Forward => {
                let is_outside_flash = request == DFU_DNLOAD
                    && value == 0
                    && data.first() == Some(&CMD_SET_ADDRESS)
                    && [OPTION_BYTES_START, BOOTLOADER_ID_ADDR].contains(&self.chip().address);
                if is_outside_flash {
                    let mut to_flash = [CMD_SET_ADDRESS, 0, 0, 0, 0];
                    to_flash[1..].copy_from_slice(&FLASH_START.to_le_bytes());
                    return self.rom.control_out(request, value, &to_flash).await;
                }
                self.rom.control_out(request, value, data).await
            }
        }
    }

    async fn control_in(
        &mut self,
        request: u8,
        value: u16,
        len: usize,
    ) -> Result<Vec<u8>, IoError> {
        match self.on_in(request, value, len) {
            Answer::Done(answer) => answer,
            Answer::Forward => {
                let answer = self.rom.control_in(request, value, len).await;
                if self.rom.left().is_some() {
                    // the bootloader jumps to the image without a reset
                    self.boot(&mut self.chip(), false);
                }
                answer
            }
        }
    }

    fn layout_string(&self) -> &str {
        G0B1_LAYOUT
    }

    fn transfer_size(&self) -> usize {
        TRANSFER_BYTES
    }
}
