#![no_main]

//! Any bytes to the check and the reader of `ww_panel`.

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    fuzz::walks::all_of_it(data);
});
