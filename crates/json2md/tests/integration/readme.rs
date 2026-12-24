use json2md::{Error, View};
use serde_json::{Value, json};

#[test]
fn release_note_files_and_invalid_title_match_the_readme() {
    let schema: Value =
        serde_json::from_str(include_str!("../../../../examples/assets/note.schema.json")).unwrap();
    let mut input: Value =
        serde_json::from_str(include_str!("../../../../examples/assets/note.json")).unwrap();
    let view = View::new(&schema, include_str!("../../../../examples/assets/note.j2")).unwrap();

    assert_eq!(
        view.render(&input).unwrap(),
        include_str!("../../../../examples/assets/note.md")
    );

    input["title"] = json!(42);
    let Error::Validation(errors) = view.render(&input).unwrap_err() else {
        panic!("the invalid title must fail schema validation");
    };
    assert_eq!(errors.issues().len(), 1);
    let issue = &errors.issues()[0];
    let diagnostic = format!("{}: {}", issue.instance_path(), issue);
    assert_eq!(diagnostic, "/title: 42 is not of type \"string\"");
    assert!(include_str!("../../../../README.md").contains(&format!("```text\n{diagnostic}\n```")));
}

#[test]
fn wrapped_optional_field_matches_the_readme() {
    const README: &str = include_str!("../../../../README.md");
    const INPUT: &str = r#"{ "document": { "title": "Release 0.1", "range": "0.1 to 0.2" } }"#;
    const TEMPLATE: &str = "# {{ document.title }}\n{% if document.range is defined %}\nVersions: {{ document.range }}\n{% endif %}\n";
    assert!(README.contains(&format!("```json\n{INPUT}\n```")));
    assert!(README.contains(&format!("```jinja\n{TEMPLATE}```")));
    let schema = README
        .split("Require the object in the schema. Leave the nested field optional.\n\n```json\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("the README contains the wrapper schema");
    let schema: Value = serde_json::from_str(schema).unwrap();
    let mut input: Value = serde_json::from_str(INPUT).unwrap();
    let view = View::new(&schema, TEMPLATE).unwrap();

    assert_eq!(
        view.render(&input).unwrap(),
        "# Release 0.1\n\nVersions: 0.1 to 0.2\n\n"
    );
    input["document"]
        .as_object_mut()
        .unwrap()
        .remove("range")
        .unwrap();
    assert_eq!(view.render(&input).unwrap(), "# Release 0.1\n\n");
}
