#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| cribble_testkit::fuzz::number(data));
