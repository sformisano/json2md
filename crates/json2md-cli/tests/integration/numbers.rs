use std::fs;

use super::support::{Assets, assert_contains, assert_failure, assert_success, read};

const EXISTING_MARKDOWN: &[u8] = b"# Existing output\n";

fn numeric_assets(schema: &str, value: &str) -> Assets {
    let assets = Assets::new();
    assets.write(&assets.schema, schema);
    assets.write(&assets.input, &format!(r#"{{"id": {value}}}"#));
    assets.write(&assets.template, "{{ id }}\n");
    assets
}

#[test]
fn wide_integers_render_exactly_to_stdout_and_files() {
    for value in [
        "18446744073709551616",
        "340282366920938463463374607431768211455",
        "-170141183460469231731687303715884105728",
    ] {
        let schema = format!(r#"{{"properties": {{"id": {{"const": {value}}}}}}}"#);
        let assets = numeric_assets(&schema, value);
        let expected = format!("{value}\n");

        assert_success(&assets.render(None), expected.as_bytes());

        let destination = assets.path("output.md");
        assert_success(&assets.render(Some(&destination)), b"");
        assert_eq!(read(&destination), expected.as_bytes());
    }
}

#[test]
fn adjacent_and_overflowing_integers_fail_without_changing_existing_output() {
    for (schema, value, cause) in [
        (
            r#"{"properties": {"id": {"const": 18446744073709551616}}}"#,
            "18446744073709551617",
            "/properties/id/const",
        ),
        (
            r#"{"properties": {"id": {"maximum": 18446744073709551616}}}"#,
            "18446744073709551617",
            "/properties/id/maximum",
        ),
        (
            "true",
            "340282366920938463463374607431768211456",
            "could not render",
        ),
        (
            "true",
            "-170141183460469231731687303715884105729",
            "could not render",
        ),
    ] {
        let assets = numeric_assets(schema, value);
        let before = assets.snapshot();
        let destination = assets.path("existing.md");
        fs::write(&destination, EXISTING_MARKDOWN).expect("prepare existing Markdown");

        for output in [None, Some(destination.as_path())] {
            let stderr = assert_failure(&assets.render(output));
            assert_contains(&stderr, cause);
            assert_eq!(read(&destination), EXISTING_MARKDOWN);
            assets.assert_unchanged(&before);
        }
    }
}
