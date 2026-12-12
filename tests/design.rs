//! The site uses the paper pipeline design system, shared byte for byte by paperlock,
//! overfull, proofback and shipout (site/pipeline.shared.css). It changes only together
//! with its version line, in all four repositories: update VERSION and HASH here too.

use std::fs;

const VERSION: &str = "v1";
/// FNV-1a 64-bit hash of the file.
const HASH: u64 = 0xf9fa_ae41_86cc_cdf7;

fn read(name: &str) -> String {
    fs::read_to_string(format!("{}/site/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn shared_design_system_is_unchanged() {
    let css = read("pipeline.shared.css");
    let first = css.lines().next().unwrap();
    assert_eq!(first, format!("/* paper pipeline design system {VERSION}"));
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in css.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    assert_eq!(
        h, HASH,
        "pipeline.shared.css changed without a new version; change all four repositories together"
    );
}

#[test]
fn pages_use_the_design_system() {
    for page in ["index.html", "404.html"] {
        let html = read(page);
        assert!(
            html.contains("data-tool=\"paperlock\""),
            "{page} sets its tool"
        );
        assert!(
            html.contains("pipeline.shared.css"),
            "{page} loads the design system"
        );
        assert!(
            html.contains("class=\"pl-bar\""),
            "{page} has the pipeline bar"
        );
        assert!(
            html.contains("class=\"pl-cards\""),
            "{page} has the pipeline cards"
        );
    }
}
