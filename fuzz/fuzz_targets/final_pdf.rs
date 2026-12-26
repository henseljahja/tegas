#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| tegas_fuzz::final_pdf(data));
