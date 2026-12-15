#![no_main]
//! Feeds arbitrary bytes to every parser that reads user-controlled text: the `\pl{}{}`
//! scanner, the include finder, `paperlock.toml`, the CSV loader and the path lookup.

use libfuzzer_sys::fuzz_target;
use std::path::Path;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = paperlock::scan::marks(text);
        let _ = paperlock::scan::includes(text);
        let _ = paperlock::Config::parse(Path::new("."), text);
        if let Ok(value) = paperlock::source::parse_csv(data) {
            let _ = paperlock::source::lookup(&value, text);
        }
    }
    let _ = paperlock::source::parse_csv(data);
});
