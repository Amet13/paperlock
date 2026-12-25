//! The install commands in the README and on the site work as written.

#[test]
fn readme_and_site_name_the_package_and_the_current_version() {
    let pages = [
        include_str!("../README.md"),
        include_str!("../site/index.html"),
        include_str!("../site/404.html"),
    ];
    // The repository holds more than one binary, so cargo needs the package name.
    let git = "cargo install --git https://github.com/Amet13/paperlock";
    for page in pages {
        let commands = page.matches(git).count();
        assert_eq!(commands, page.matches(&format!("{git} paperlock")).count());
    }
    let pin = format!("Amet13/paperlock@v{}", env!("CARGO_PKG_VERSION"));
    assert!(pages[0].contains(&pin), "README must use {pin}");
}

#[test]
fn template_workflow_pins_this_release_and_builds_before_overfull() {
    let workflow = include_str!("../templates/paper/.github/workflows/paper.yml");
    let pin = format!("Amet13/paperlock@v{}", env!("CARGO_PKG_VERSION"));
    assert!(workflow.contains(&pin), "the template must use {pin}");
    let build = workflow.find("latexmk").expect("a LaTeX build step");
    assert!(build < workflow.find("Amet13/overfull@").unwrap());
}
