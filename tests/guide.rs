//! Check the published examples before rustdoc executes them with Bun.

mod guide_support;
use guide_support::examples;
use rstest::rstest;

const GUIDE: &str = include_str!("../docs/users-guide.md");

#[test]
fn guide_registers_the_live_lifecycle_example() -> Result<(), String> {
    let examples = examples(GUIDE)?;
    if !examples.contains_key("simulator-lifecycle") {
        return Err("missing simulator-lifecycle example".to_owned());
    }
    Ok(())
}

#[rstest]
#[case("```rust", "unmarked fence")]
#[case("~~~rust", "unmarked fence")]
#[case("<!-- tested-example:  -->", "missing identifier")]
#[case("<!-- tested-example: other -->", "missing live Rust fence")]
#[case(
    "<!-- tested-example: other -->\n```rust,ignore,standalone_crate\nrun();",
    "unterminated example"
)]
#[case(
    "<!-- tested-example: other -->\n```rust,ignore,standalone_crate\n```",
    "empty example"
)]
#[case(GUIDE, "duplicate identifier")]
fn rejects_invalid_additions(#[case] addition: &str, #[case] expected: &str) {
    let result = examples(&format!("{GUIDE}\n{addition}")).err();
    assert!(
        result
            .as_deref()
            .is_some_and(|error| error.starts_with(expected)),
        "expected {expected}, received {result:?}"
    );
}

#[rstest]
#[case::flush("", true)]
#[case::three_spaces("   ", true)]
#[case::four_spaces("    ", false)]
#[case::tab("\t", false)]
fn closing_fence_indentation(#[case] indent: &str, #[case] valid: bool) {
    let document = format!(
        "<!-- tested-example: demo -->\n```rust,ignore,standalone_crate\nrun();\n{indent}```"
    );
    let result = examples(&document);
    assert_eq!(
        result.is_ok(),
        valid,
        "unexpected closing fence classification for {indent:?}: {result:?}"
    );
}
