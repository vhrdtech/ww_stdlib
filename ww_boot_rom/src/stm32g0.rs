//! First flash of an STM32G0B1 / G0C1 (512 KiB) through its system bootloader: the image in an order an interruption
//! cannot turn into a dead board, and the option bit that makes the BOOT0 pin work.
//!
//! Three facts of the chip shape this module (RM0444, AN2606, ES0548):
//!
//! - From the factory the BOOT0 pin is ignored (`nBOOT_SEL` = 1), and the bootloader starts only while the first
//!   doubleword of the flash is blank. [`write_image`] therefore programs that doubleword last, after everything else
//!   is verified: until then a power cycle ends in the bootloader again.
//! - Changing any option erases and programs all of them. Losing power in those milliseconds can lock the chip for
//!   good (RM0444 3.4.2, ES0548 2.2.9). [`use_boot0_pin`] sends one write, only when it is needed, and never repeats it.
//! - The bootloader names only the flash in its DFU descriptors, for every alternate setting. The option bytes answer
//!   at their address through the same setting, so what is read there is checked before anything is written.

use ww_stm32_dfu::proto::DfuStatus;
use ww_stm32_dfu::{DfuIo, Dfuse, FlashOptions, Image, Progress};

/// Start of the flash, where the chip boots.
pub const FLASH_START: u32 = 0x0800_0000;
/// Erase unit of the flash.
pub const FLASH_PAGE_BYTES: u32 = 2048;
/// Pages of the 512 KiB parts, both banks.
pub const FLASH_PAGES: u32 = 256;
/// Programming unit of the flash, and what the chip looks at to tell whether the flash is empty.
pub const DOUBLEWORD_BYTES: usize = 8;

/// Start of the option bytes (RM0444 Table 17). `FLASH_OPTR` is the first doubleword.
pub const OPTION_BYTES_START: u32 = 0x1FFF_7800;
/// Size of the option bytes, read and written as one block (AN3156 4.1, 5.1).
pub const OPTION_BYTES_LEN: usize = 128;

/// Where the bootloader keeps its id (AN2606, STM32G0B1xx/G0C1xx).
pub const BOOTLOADER_ID_ADDR: u32 = 0x1FFF_9FFE;
/// The bootloader's id: V9.2.
pub const BOOTLOADER_ID: u8 = 0x92;

/// `RDP` value of readout protection level 0, any other value protects the chip.
const RDP_LEVEL_0: u8 = 0xAA;
const NSWAP_BANK: u32 = 1 << 20;
const NBOOT_SEL: u32 = 1 << 24;

/// Why the first flash of an STM32G0B1 stopped.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Every STM32 bootloader has the same USB ids; this one is not a 512 KiB STM32G0B1 / G0C1.
    #[error("not a 512 KiB STM32G0B1: {0}")]
    OtherChip(String),
    /// Readout protection is on: going back to level 0 erases the chip, so that is not done here.
    #[error("the chip is readout protected, only level 0 can be flashed")]
    ReadProtected,
    /// `FLASH_OPTR` and its complement do not match, or it did not read back whole.
    #[error("the option bytes do not read back consistently: {0}")]
    BadOptionBytes(String),
    /// The flash is empty; the option bytes are changed only with a firmware in place.
    #[error("there is no firmware in the flash")]
    NoFirmware,
    /// The bootloader answered the option write with an error status, nothing was changed.
    #[error("the bootloader refused the option byte write: {0}")]
    WriteRefused(DfuStatus),
    #[error(transparent)]
    Dfu(#[from] ww_stm32_dfu::Error),
}

/// The option bytes as read, `FLASH_OPTR` checked against its complement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionBytes {
    block: [u8; OPTION_BYTES_LEN],
}

impl OptionBytes {
    /// Checks a block read at [`OPTION_BYTES_START`].
    pub fn from_block(block: &[u8]) -> Result<Self, Error> {
        let Ok(block) = <[u8; OPTION_BYTES_LEN]>::try_from(block) else {
            return Err(Error::BadOptionBytes(format!(
                "{} of {OPTION_BYTES_LEN} bytes",
                block.len()
            )));
        };
        let options = Self { block };
        let (optr, complement) = (options.word(0), options.word(4));
        if optr != !complement {
            return Err(Error::BadOptionBytes(format!(
                "FLASH_OPTR {optr:#010x}, complement {complement:#010x}"
            )));
        }
        Ok(options)
    }

    fn word(&self, at: usize) -> u32 {
        let b = &self.block;
        u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
    }

    /// `FLASH_OPTR`.
    pub fn optr(&self) -> u32 {
        self.word(0)
    }

    /// The block as read.
    pub fn block(&self) -> &[u8; OPTION_BYTES_LEN] {
        &self.block
    }

    /// Readout protection is at level 0: everything can be read and written.
    pub fn is_unprotected(&self) -> bool {
        self.block[0] == RDP_LEVEL_0
    }

    /// The BOOT0 pin chooses between the flash and the bootloader (`nBOOT_SEL` = 0).
    pub fn boot0_from_pin(&self) -> bool {
        self.optr() & NBOOT_SEL == 0
    }

    /// The same options with `nBOOT_SEL` = 0, in the value and in its complement; no other bit differs.
    fn with_boot0_from_pin(&self) -> Self {
        let optr = self.optr() & !NBOOT_SEL;
        let mut block = self.block;
        block[..4].copy_from_slice(&optr.to_le_bytes());
        block[4..8].copy_from_slice(&(!optr).to_le_bytes());
        Self { block }
    }
}

/// What [`use_boot0_pin`] did.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Boot0Pin {
    /// The bit was right already, nothing was written.
    AlreadySet,
    /// The one write went out and the chip resets to load it. The bootloader cannot answer after that, so the result
    /// is only known once the option bytes are read again.
    Written,
}

/// Reads the option bytes and refuses a chip this module must not touch: another STM32, swapped flash banks or
/// readout protection.
pub async fn check_chip<I: DfuIo>(dfu: &mut Dfuse<I>) -> Result<OptionBytes, Error> {
    let layout = dfu.layout();
    let is_g0b1 = matches!(layout.regions.as_slice(), [r]
        if r.start == FLASH_START && r.sector_size == FLASH_PAGE_BYTES && r.sectors == FLASH_PAGES);
    if !is_g0b1 {
        return Err(Error::OtherChip(format!(
            "its bootloader describes other memory (\"{}\")",
            layout.name
        )));
    }
    dfu.to_idle().await?;
    // the id is a second opinion: a bootloader that does not let it be read is judged by its option bytes
    match dfu.read(BOOTLOADER_ID_ADDR, 2, &mut |_| {}).await {
        Ok(id) if id.first() == Some(&BOOTLOADER_ID) => {}
        Ok(id) => {
            return Err(Error::OtherChip(format!("bootloader id {id:02x?}")));
        }
        Err(e) => {
            fail_if_protected(dfu).await?;
            tracing::debug!("the bootloader id cannot be read: {e}");
            dfu.to_idle().await?;
        }
    }
    let options = read_option_bytes(dfu).await?;
    // also what tells a 512 KiB STM32L4 with the same memory map apart: this bit is 0 there from the factory
    if options.optr() & NSWAP_BANK == 0 {
        return Err(Error::OtherChip(format!(
            "FLASH_OPTR {:#010x} has the flash banks swapped",
            options.optr()
        )));
    }
    Ok(options)
}

/// Reads the option bytes; an error when the chip is readout protected.
pub async fn read_option_bytes<I: DfuIo>(dfu: &mut Dfuse<I>) -> Result<OptionBytes, Error> {
    if dfu.transfer_size() < OPTION_BYTES_LEN {
        return Err(Error::OtherChip(format!(
            "{} byte transfers cannot carry the option bytes",
            dfu.transfer_size()
        )));
    }
    let block = match dfu
        .read(OPTION_BYTES_START, OPTION_BYTES_LEN, &mut |_| {})
        .await
    {
        Ok(block) => block,
        Err(e) => {
            fail_if_protected(dfu).await?;
            return Err(e.into());
        }
    };
    let options = OptionBytes::from_block(&block)?;
    if !options.is_unprotected() {
        return Err(Error::ReadProtected);
    }
    Ok(options)
}

/// After a failed request: [`Error::ReadProtected`] when readout protection was the reason.
async fn fail_if_protected<I: DfuIo>(dfu: &mut Dfuse<I>) -> Result<(), Error> {
    match dfu.get_status().await?.status {
        DfuStatus::Vendor => Err(Error::ReadProtected),
        _ => Ok(()),
    }
}

/// Erases, writes and verifies `image`, its first doubleword last.
///
/// Until that doubleword is in place the flash counts as empty, so a chip that loses power on the way starts its
/// bootloader again and can be flashed from the beginning. The doubleword itself takes the chip about 0.1 ms.
pub async fn write_image<I: DfuIo>(
    dfu: &mut Dfuse<I>,
    image: &Image,
    progress: &mut impl Progress,
) -> Result<(), Error> {
    let mut rest = image.aligned(DOUBLEWORD_BYTES as u32)?;
    let first = rest
        .segments
        .iter_mut()
        .find(|s| s.addr == FLASH_START)
        .ok_or_else(|| {
            ww_stm32_dfu::Error::Image(format!("nothing at {FLASH_START:#010x}, where it starts"))
        })?;
    let head: Vec<u8> = first.data.drain(..DOUBLEWORD_BYTES).collect();
    first.addr += DOUBLEWORD_BYTES as u32;
    rest.segments.retain(|s| !s.data.is_empty());
    if is_blank(&head) {
        return Err(ww_stm32_dfu::Error::Image("it starts with blank flash".into()).into());
    }

    dfu.to_idle().await?;
    // whatever was there stops being bootable before anything else changes
    dfu.erase_sector(FLASH_START).await?;
    let options = FlashOptions {
        align: DOUBLEWORD_BYTES as u32,
        no_verify: false,
    };
    dfu.flash(&rest, &options, progress).await?;

    if let Err(e) = write_head(dfu, &head).await {
        // back to empty, so that the bootloader starts next time; with the link gone there is nothing left to do
        if dfu.to_idle().await.is_ok()
            && let Err(erase) = dfu.erase_sector(FLASH_START).await
        {
            tracing::warn!("erasing the first page after a failed write: {erase}");
        }
        return Err(e.into());
    }
    Ok(())
}

async fn write_head<I: DfuIo>(dfu: &mut Dfuse<I>, head: &[u8]) -> Result<(), ww_stm32_dfu::Error> {
    dfu.write(FLASH_START, head, &mut |_| {}).await?;
    let back = dfu.read(FLASH_START, head.len(), &mut |_| {}).await?;
    match (0u32..)
        .zip(head.iter().zip(&back))
        .find(|(_, (w, r))| w != r)
    {
        Some((i, (&wrote, &read))) => Err(ww_stm32_dfu::Error::Verify {
            addr: FLASH_START + i,
            wrote,
            read,
        }),
        None => Ok(()),
    }
}

/// Makes the BOOT0 pin start the bootloader (`nBOOT_SEL` = 0), every other option as it was read.
///
/// Call it with the image written and verified: an empty flash is refused. The write goes out at most once and is
/// never repeated here. After [`Boot0Pin::Written`] the chip resets: find it again, in the firmware or in the
/// bootloader, and read the option bytes before telling anyone it worked.
///
/// The board must keep its power meanwhile: a chip that loses it while its options are programmed can lock for good.
pub async fn use_boot0_pin<I: DfuIo>(dfu: &mut Dfuse<I>) -> Result<Boot0Pin, Error> {
    let options = check_chip(dfu).await?;
    if options.boot0_from_pin() {
        return Ok(Boot0Pin::AlreadySet);
    }
    let head = dfu.read(FLASH_START, DOUBLEWORD_BYTES, &mut |_| {}).await?;
    if is_blank(&head) {
        return Err(Error::NoFirmware);
    }
    // on its own first: an error here is certain to have changed nothing
    dfu.set_address(OPTION_BYTES_START).await?;
    let wanted = options.with_boot0_from_pin();
    match dfu
        .write(OPTION_BYTES_START, wanted.block(), &mut |_| {})
        .await
    {
        Ok(()) => Ok(Boot0Pin::Written),
        Err(ww_stm32_dfu::Error::Device { status, .. }) => Err(Error::WriteRefused(status)),
        // the chip resets before it answers; a link lost at this point looks the same
        Err(e) => {
            tracing::debug!("the bootloader is gone after the option byte write: {e}");
            Ok(Boot0Pin::Written)
        }
    }
}

fn is_blank(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| *b == 0xFF)
}
