use std::error::Error as _;

use json2md::{Error, View};
use serde_json::{Value, json};

#[test]
fn numbers_preserve_interpolation_type_tests_and_arithmetic() {
    let view = View::new(
        &json!({
            "type": "object",
            "required": ["value"],
            "properties": {"value": {"type": "number"}}
        }),
        "{{ value }}|{{ value is number }}|{{ value + 1 }}",
    )
    .unwrap();

    for (value, expected) in [
        (json!(42), "42|True|43"),
        (json!(-7), "-7|True|-6"),
        (json!(1.25), "1.25|True|2.25"),
    ] {
        assert_eq!(view.render(&json!({"value": value})).unwrap(), expected);
    }
}

#[test]
fn nested_numbers_preserve_numeric_behavior_and_large_integer_output() {
    let view = View::new(
        &json!(true),
        "{{ record.count + values[0] }}|{{ values[0] is number }}|{{ max_unsigned }}|{{ min_signed }}",
    )
    .unwrap();
    let input = json!({
        "record": {"count": 7},
        "values": [3],
        "max_unsigned": u64::MAX,
        "min_signed": i64::MIN
    });

    assert_eq!(
        view.render(&input).unwrap(),
        "10|True|18446744073709551615|-9223372036854775808"
    );
}

#[test]
fn renders_finite_float_extremes() {
    let view = View::new(&json!(true), "{{ value is number }}|{{ value > 0 }}").unwrap();

    for value in [f64::MAX, f64::MIN_POSITIVE, f64::from_bits(1)] {
        assert_eq!(view.render(&json!({"value": value})).unwrap(), "True|True");
    }
}

#[test]
fn wide_integer_and_exponent_limits_follow_the_json_representation() {
    let view = View::new(&json!(true), "{{ value }}").unwrap();

    for raw in [
        "18446744073709551616",
        "-9223372036854775809",
        "340282366920938463463374607431768211455",
        "-170141183460469231731687303715884105728",
    ] {
        assert_eq!(view.render(&json!({"value": parse(raw)})).unwrap(), raw);
    }

    for raw in [
        "340282366920938463463374607431768211456",
        "-170141183460469231731687303715884105729",
        "1e999",
    ] {
        let input = json!({"value": parse(raw)});
        view.validate(&input)
            .expect("the schema accepts the number");
        let error = view
            .render(&input)
            .expect_err("the renderer rejects an out-of-range number");
        assert!(matches!(error, Error::Render { .. }), "{raw}");
        assert!(error.source().is_some());
    }
}

#[test]
fn schema_constraints_distinguish_adjacent_wide_integers() {
    // Each rejected value differs from an accepted one by less than f64 can represent.
    for (constraint, accepted, rejected) in [
        (
            r#"{"const": 18446744073709551616}"#,
            "18446744073709551616",
            "18446744073709551617",
        ),
        (
            r#"{"const": -18446744073709551616}"#,
            "-18446744073709551616",
            "-18446744073709551617",
        ),
        (
            r#"{"enum": [18446744073709551616]}"#,
            "18446744073709551616",
            "18446744073709551617",
        ),
        (
            r#"{"maximum": 18446744073709551616}"#,
            "18446744073709551616",
            "18446744073709551617",
        ),
        (
            r#"{"minimum": 18446744073709551617}"#,
            "18446744073709551617",
            "18446744073709551616",
        ),
        (
            r#"{"exclusiveMaximum": 18446744073709551617}"#,
            "18446744073709551616",
            "18446744073709551617",
        ),
        (
            r#"{"exclusiveMinimum": 18446744073709551616}"#,
            "18446744073709551617",
            "18446744073709551616",
        ),
        (
            r#"{"multipleOf": 2}"#,
            "18446744073709551616",
            "18446744073709551617",
        ),
        (
            r#"{"uniqueItems": true}"#,
            "[18446744073709551616, 18446744073709551617]",
            "[18446744073709551616, 18446744073709551616]",
        ),
    ] {
        let schema: Value =
            serde_json::from_str(&format!(r#"{{"properties": {{"value": {constraint}}}}}"#))
                .expect("valid schema text");
        let view = View::new(&schema, "{{ value }}").expect("compile the numeric constraint");
        let input = |raw| json!({"value": parse(raw)});

        assert_eq!(
            view.render(&input(accepted)).unwrap(),
            accepted,
            "{constraint}"
        );
        let Err(Error::Validation(errors)) = view.render(&input(rejected)) else {
            panic!("{constraint} must reject {rejected}");
        };
        assert_eq!(errors.issues()[0].instance_path(), "/value");
    }
}

#[test]
fn validation_distinguishes_integers_beyond_the_rendering_range() {
    let schema = parse(r#"{"maximum": 680564733841876926926749214863536422912}"#);
    let view = View::new(&schema, "").unwrap();

    assert!(
        view.validate(&parse("680564733841876926926749214863536422912"))
            .is_ok()
    );
    assert!(
        view.validate(&parse("680564733841876926926749214863536422913"))
            .is_err()
    );
}

fn parse(raw: &str) -> Value {
    serde_json::from_str(raw).expect("valid JSON text")
}

#[test]
fn number_marker_key_is_a_number_when_parsed_and_an_object_when_constructed() {
    let view = View::new(&json!(true), "{{ value is number }}|{{ value is mapping }}").unwrap();

    let parsed = parse(r#"{"value": {"$serde_json::private::Number": "7"}}"#);
    assert_eq!(view.render(&parsed).unwrap(), "True|False");

    let constructed = json!({"value": {"$serde_json::private::Number": "7"}});
    assert_eq!(view.render(&constructed).unwrap(), "False|True");
}
