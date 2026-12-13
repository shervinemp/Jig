//! Differential compatibility tests against the reference ecosystems.
//!
//! Dev-only: neither Jinja nor a full JSON Schema validator ships in the binary.
//! These tests pin two things:
//!
//! 1. the supported subset behaves like the industry reference implementation
//!    (Jinja2 semantics via `minijinja`, JSON Schema Draft 2020-12 via `jsonschema`,
//!    SemVer 2.0.0 via `semver`, agentskills.io v1 rules for `SKILL.md`);
//! 2. every known divergence is asserted explicitly with both outputs, so the
//!    compatibility surface cannot drift silently.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use skillbuild::params::{check_schema, validate};

// ---------------------------------------------------------------- Jinja helpers

fn jinja_env() -> minijinja::Environment<'static> {
    let mut env = minijinja::Environment::new();
    // Match the spec's whitespace rules: a block tag alone on a line consumes it.
    let mut syntax = minijinja::syntax::SyntaxConfig::builder();
    syntax
        .trim_blocks(true)
        .lstrip_blocks(true)
        .keep_trailing_newline(true);
    env.set_syntax(syntax.build().unwrap());
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
    env
}

fn to_mj(value: &Value) -> minijinja::Value {
    match value {
        Value::Null => minijinja::Value::from(()),
        Value::Bool(b) => minijinja::Value::from(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                minijinja::Value::from(i)
            } else if let Some(u) = n.as_u64() {
                minijinja::Value::from(u)
            } else {
                minijinja::Value::from(n.as_f64().unwrap_or(f64::NAN))
            }
        }
        Value::String(s) => minijinja::Value::from(s.clone()),
        Value::Array(items) => items.iter().map(to_mj).collect(),
        Value::Object(map) => {
            minijinja::Value::from_pairs(map.iter().map(|(k, v)| (k.clone(), to_mj(v))))
        }
    }
}

fn ours(src: &str, scope: &Value) -> Result<String, String> {
    skillbuild::template::render_template(src, scope, &HashMap::new()).map_err(|e| e.to_string())
}

fn jinja(env: &minijinja::Environment<'static>, src: &str, scope: &Value) -> String {
    env.render_str(src, to_mj(scope))
        .unwrap_or_else(|e| panic!("reference jinja failed on {src:?}: {e}"))
}

// ------------------------------------------------------------------ Jinja compat

#[test]
fn jinja_subset_matches_reference() {
    let env = jinja_env();
    let cases: &[(&str, Value)] = &[
        ("Hi {{ params.name }}", json!({"params": {"name": "Ada"}})),
        ("{{ params.n }} items", json!({"params": {"n": 42}})),
        (
            "{% if params.x %}yes{% else %}no{% endif %}",
            json!({"params": {"x": true}}),
        ),
        (
            "{% if params.x %}yes{% else %}no{% endif %}",
            json!({"params": {"x": false}}),
        ),
        (
            "{% if params.t == \"high\" %}H{% elif params.t == \"low\" %}L{% else %}M{% endif %}",
            json!({"params": {"t": "low"}}),
        ),
        (
            "{% if \"security\" in params.tags %}has{% endif %}",
            json!({"params": {"tags": ["security", "api"]}}),
        ),
        (
            "{% if params.a not in params.tags %}missing{% endif %}",
            json!({"params": {"a": "x", "tags": ["y"]}}),
        ),
        (
            "{% if params.a != params.b %}diff{% endif %}",
            json!({"params": {"a": "x", "b": "y"}}),
        ),
        (
            "{% if not params.flag %}off{% endif %}",
            json!({"params": {"flag": false}}),
        ),
        (
            "{% if params.a and params.b %}both{% endif %}",
            json!({"params": {"a": 1, "b": "x"}}),
        ),
        (
            "{% if params.a or params.b %}either{% else %}neither{% endif %}",
            json!({"params": {"a": 0, "b": ""}}),
        ),
        (
            "{{ params.xs | join(\", \") }}",
            json!({"params": {"xs": ["a", "b"]}}),
        ),
        ("{{ \"ABC\" | lower }}", json!({})),
        (
            "{{ params.missing | default(\"fallback\") }}",
            json!({"params": {}}),
        ),
        (
            "A\n{% if params.on %}\nB\n{% endif %}\nC",
            json!({"params": {"on": true}}),
        ),
        ("C {{- params.x -}} D", json!({"params": {"x": "X"}})),
    ];
    for (src, scope) in cases {
        let ours = ours(src, scope).unwrap_or_else(|e| panic!("ours failed on {src:?}: {e}"));
        let reference = jinja(&env, src, scope);
        assert_eq!(ours, reference, "diverged from Jinja on {src:?}");
    }
}

/// Divergences are intentional and documented in SPEC Section 7. Each one is
/// asserted on both sides so a change in either engine fails this test.
#[test]
fn jinja_known_divergences_are_pinned() {
    let env = jinja_env();

    // 1. Number interpolation: the spec renders shortest round-trip ("1"),
    //    Jinja renders the float verbatim ("1.0").
    assert_eq!(ours("{{ 1.0 }}", &json!({})).unwrap(), "1");
    assert_eq!(jinja(&env, "{{ 1.0 }}", &json!({})), "1.0");

    // 2. `default` also replaces null (SPEC 7.3); Jinja only replaces undefined.
    let scope = json!({"params": {"x": null}});
    assert_eq!(
        ours("{{ params.x | default(\"d\") }}", &scope).unwrap(),
        "d"
    );
    assert_eq!(
        jinja(&env, "{{ params.x | default(\"d\") }}", &scope),
        "None"
    );

    // 3. Strict comparison: bool vs number is a type error for us, coerced by Jinja.
    assert!(ours(
        "{% if params.b == 1 %}{% endif %}",
        &json!({"params": {"b": true}})
    )
    .is_err());
    assert_eq!(
        jinja(
            &env,
            "{% if params.b == 1 %}eq{% endif %}",
            &json!({"params": {"b": true}})
        ),
        "eq"
    );

    // 4. Inline block tags: Jinja's trim_blocks eats the newline after any block
    //    tag; the spec only consumes a block that is alone on its line.
    let src = "a {% if params.on %}\nb{% endif %}\nc";
    let scope = json!({"params": {"on": true}});
    assert_eq!(ours(src, &scope).unwrap(), "a \nb\nc");
    assert_eq!(jinja(&env, src, &scope), "a bc");

    // 5. Explicit block trims: `{%-` trims adjacent whitespace literally (SPEC 7.4),
    //    while Jinja's `-` also combines with trim_blocks to eat whole lines.
    let src = "A\n{%- if params.on %}\nB\n{%- endif %}\nC";
    let scope = json!({"params": {"on": true}});
    assert_eq!(ours(src, &scope).unwrap(), "A\nB\nC");
    assert_eq!(jinja(&env, src, &scope), "ABC");
}

// ------------------------------------------------------------- JSON Schema compat

#[test]
fn json_schema_subset_matches_reference() {
    let cases: &[(Value, Value, bool)] = &[
        (json!({"type": "string"}), json!("x"), true),
        (json!({"type": "string"}), json!(1), false),
        (json!({"type": "number"}), json!(1.5), true),
        (json!({"type": "integer"}), json!(2), true),
        // JSON Schema: an integral float is an integer.
        (json!({"type": "integer"}), json!(2.0), true),
        (json!({"type": "integer"}), json!(2.5), false),
        (json!({"enum": ["a", "b"]}), json!("a"), true),
        (json!({"enum": ["a", "b"]}), json!("c"), false),
        (
            json!({"type": "number", "minimum": 1, "maximum": 3}),
            json!(2),
            true,
        ),
        (
            json!({"type": "number", "minimum": 1, "maximum": 3}),
            json!(4),
            false,
        ),
        (
            json!({"type": "string", "minLength": 2, "maxLength": 3}),
            json!("ab"),
            true,
        ),
        (
            json!({"type": "string", "minLength": 2, "maxLength": 3}),
            json!("a"),
            false,
        ),
        (
            json!({"type": "string", "minLength": 2, "maxLength": 3}),
            json!("abcd"),
            false,
        ),
        (
            json!({"type": "string", "pattern": "^[a-z]+$"}),
            json!("abc"),
            true,
        ),
        (
            json!({"type": "string", "pattern": "^[a-z]+$"}),
            json!("ABC"),
            false,
        ),
        (
            json!({"type": "array", "items": {"type": "integer"}}),
            json!([1, 2]),
            true,
        ),
        (
            json!({"type": "array", "items": {"type": "integer"}}),
            json!([1, "x"]),
            false,
        ),
        (
            json!({"type": "object", "required": ["a"], "properties": {"a": {"type": "string"}}}),
            json!({"a": "x"}),
            true,
        ),
        (
            json!({"type": "object", "required": ["a"], "properties": {"a": {"type": "string"}}}),
            json!({}),
            false,
        ),
        (
            json!({"type": "object", "required": ["a"], "properties": {"a": {"type": "string"}}}),
            json!({"a": 1}),
            false,
        ),
        (
            json!({"type": "object", "additionalProperties": false, "properties": {"a": {}}}),
            json!({"a": 1, "b": 2}),
            false,
        ),
    ];
    for (schema, instance, expect) in cases {
        check_schema(schema, "params").unwrap();
        let ours = validate(schema, instance, "params").is_ok();
        let reference = jsonschema::validator_for(schema)
            .unwrap()
            .is_valid(instance);
        assert_eq!(
            ours, reference,
            "diverged from JSON Schema on schema {schema} instance {instance}"
        );
        assert_eq!(ours, *expect, "wrong expectation for {schema} / {instance}");
    }
}

// ------------------------------------------------------- ecosystem format checks

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            // Build artifacts and caches are not sources.
            if name == "dist" || name == ".skillbuild-cache" || name == "target" {
                continue;
            }
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn repo_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    walk(&root.join("examples"), &mut files);
    walk(&root.join("spec").join("conformance"), &mut files);
    files
}

/// Every declared version must be valid SemVer 2.0.0 (SPEC Section 2).
#[test]
fn manifest_versions_are_semver() {
    let mut checked = 0;
    for path in repo_files() {
        if path.file_name().and_then(|n| n.to_str()) != Some("skillbuild.yaml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let version = text
            .lines()
            .find_map(|line| line.strip_prefix("version:"))
            .unwrap_or_else(|| panic!("{}: no version field", path.display()));
        semver::Version::parse(version.trim().trim_matches('"'))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        checked += 1;
    }
    assert!(checked > 0, "no manifests checked");
}

/// `SKILL.md` frontmatter must stay valid against the agentskills.io v1 rules
/// (SPEC Section 3): required name/description, allowed keys only, name charset.
#[test]
fn skill_md_frontmatter_is_v1_valid() {
    const V1_KEYS: &[&str] = &[
        "name",
        "description",
        "license",
        "compatibility",
        "metadata",
        "allowed-tools",
    ];
    let name_re = regex::Regex::new(r"^[a-z0-9]+(-[a-z0-9]+)*$").unwrap();
    let mut checked = 0;
    for path in repo_files() {
        if path.file_name().and_then(|n| n.to_str()) != Some("SKILL.md") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let rest = text
            .strip_prefix("---\n")
            .unwrap_or_else(|| panic!("{}: no frontmatter", path.display()));
        let end = rest
            .find("\n---")
            .unwrap_or_else(|| panic!("{}: unterminated frontmatter", path.display()));
        let front: serde_yaml_ng::Value = serde_yaml_ng::from_str(&rest[..end]).unwrap();
        let map = front
            .as_mapping()
            .unwrap_or_else(|| panic!("{}: frontmatter is not a mapping", path.display()));
        for key in map.keys() {
            let key = key.as_str().unwrap_or("");
            assert!(
                V1_KEYS.contains(&key),
                "{}: v1-invalid frontmatter key {key:?}",
                path.display()
            );
        }
        let name = map
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("{}: missing name", path.display()));
        assert!(
            name.len() <= 64 && name_re.is_match(name),
            "{}: v1-invalid name {name:?}",
            path.display()
        );
        let description = map
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("{}: missing description", path.display()));
        assert!(
            !description.is_empty() && description.chars().count() <= 1024,
            "{}: v1-invalid description",
            path.display()
        );
        checked += 1;
    }
    assert!(checked > 0, "no SKILL.md files checked");
}
