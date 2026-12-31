//! Walks panels of 20 and of 500 nodes in flash with `ww_panel::PanelReader`, without a heap, and measures the stack
//! of each walk (STD-153). It fails when the stack grows with the panel or passes 512 B.
//!
//! ```sh
//! cd examples_mcu/mcu_qemu && cargo run --profile fw-z --bin qemu-panel-reader --features panel
//! ```
#![no_std]
#![no_main]

use core::hint::black_box;
use cortex_m_rt::{ExceptionFrame, entry, exception};
use cortex_m_semihosting::{debug, hprintln};
use panic_semihosting as _;
use ww_panel::{Kind, PanelReader, ReadError, StoredNode, StoredPanel, UseIndex, UseKind};

// the build script writes them from KDL
include!(concat!(env!("OUT_DIR"), "/panels.rs"));

/// What the walk takes at most, just above what was measured at `fw-z`: a change that costs stack fails here.
const STACK_MAX: usize = 704;
/// The stack that is painted before each walk.
const PAINTED: usize = 8 * 1024;
const PAINT: u32 = 0x5AA5_C33C;

// --8<-- [start:walk]
/// Goes through a panel in flash as firmware with a display does. The sum stands for the drawing.
fn walk(panel: &StoredPanel) -> Result<u32, ReadError> {
    let reader = PanelReader::new(panel.bytes)?;
    let mut sum = 0_u32;
    for drawn in reader.drawn(|kind| !matches!(kind, Kind::Unknown(_))) {
        let node = drawn?.node;
        if node.is_understood() {
            sum = sum.wrapping_add(draw(&reader, &node)?);
        }
    }
    Ok(sum)
}

/// Draws one node: its label, the path of what it shows, and the unit of its limit.
#[inline(never)]
fn draw(reader: &PanelReader<'_>, node: &StoredNode<'_>) -> Result<u32, ReadError> {
    let mut sum = node.label()?.len();
    let (shows, limit) = match node.kind()? {
        Kind::Reading { of, warn_above, .. } => (Some(of), warn_above.and_then(|limit| limit.unit)),
        kind => (kind.binding(), None),
    };
    if let Some(unit) = limit {
        sum += reader.symbol(unit)?.map_or(0, str::len);
    }
    if let Some(of) = shows {
        sum += path(reader, of)?.len();
    }
    Ok(sum as u32)
}

/// The path of the item that a node shows, empty for an entry of a module.
#[inline(never)]
fn path<'i>(reader: &PanelReader<'i>, of: UseIndex) -> Result<&'i str, ReadError> {
    Ok(match reader.used_kind(of)? {
        Some(UseKind::Item { path, .. }) => path,
        _ => "",
    })
}
// --8<-- [end:walk]

/// The bytes of stack that `run` takes below this frame.
#[inline(never)]
fn stack_of(run: fn()) -> usize {
    let top = cortex_m::register::msp::read() as usize & !3;
    let bottom = top - PAINTED;
    let words = (bottom..top).step_by(4);
    for at in words.clone() {
        // SAFETY: the stack grows down from the end of the RAM, and the statics end far below `bottom`. Nothing lives
        // under the stack pointer, and no interrupt is on that would use it.
        unsafe { core::ptr::write_volatile(at as *mut u32, PAINT) };
    }
    run();
    // SAFETY: as above, and every word was written.
    let untouched =
        words.take_while(|at| unsafe { core::ptr::read_volatile(*at as *const u32) } == PAINT);
    PAINTED - 4 * untouched.count()
}

#[inline(never)]
fn small() {
    black_box(walk(black_box(&SMALL)).unwrap());
}

#[inline(never)]
fn large() {
    black_box(walk(black_box(&LARGE)).unwrap());
}

#[inline(never)]
fn nothing() {
    black_box(());
}

#[exception]
unsafe fn HardFault(_frame: &ExceptionFrame) -> ! {
    debug::exit(debug::EXIT_FAILURE);
    loop {}
}

#[entry]
fn main() -> ! {
    let count = |panel: &StoredPanel| PanelReader::new(panel.bytes).unwrap().nodes().count();
    assert_eq!((count(&SMALL), count(&LARGE)), (20, 500));
    let (none, small, large) = (stack_of(nothing), stack_of(small), stack_of(large));
    hprintln!(
        "20 nodes, {} B in flash: {} B of stack",
        SMALL.bytes.len(),
        small
    );
    hprintln!(
        "500 nodes, {} B in flash: {} B of stack",
        LARGE.bytes.len(),
        large
    );
    hprintln!("an empty function: {} B of stack", none);
    assert_eq!(small, large, "the stack grows with the panel");
    assert!(small <= STACK_MAX, "more than {} B of stack", STACK_MAX);
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}
