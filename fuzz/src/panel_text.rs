#![no_main]

//! Any text to `ww_panel_kdl`; a panel it reads is written and read back unchanged.

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    fuzz::text::read_and_write(data);
});
