//! AOT interface flattening for wrapper skills.

use std::fs;
use std::path::Path;

use serde_json::{json, Map};
use skillbuild::compiler::CompileOptions;
use skillbuild::wrap::{wrap_import, WrapOptions};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "skillbuild-wrap-{}-{tag}-{unique}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Parent with a `ticket` param importing `base` (strictness + focus).
fn workspace(tag: &str, parent_params: &str) -> std::path::PathBuf {
    let ws = temp_dir(tag);
    let parent = ws.join("parent");
    write(
        &parent.join("SKILL.md"),
        "---\nname: parent\ndescription: t\n---\nfallback\n",
    );
    write(
        &parent.join("skillbuild.yaml"),
        &format!(
            "name: parent\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\nparams:\n{parent_params}imports:\n  base:\n    ref: \"path:../base\"\n    mode: inline\n"
        ),
    );
    let base = ws.join("base");
    write(
        &base.join("SKILL.md"),
        "---\nname: base\ndescription: t\n---\nfallback\n",
    );
    write(
        &base.join("skillbuild.yaml"),
        "name: base\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\nparams:\n  type: object\n  required: [focus]\n  properties:\n    strictness:\n      type: string\n      enum: [low, high]\n      default: low\n    focus:\n      type: string\n",
    );
    ws
}

#[test]
fn flattens_child_params_with_bindings() {
    let ws = workspace(
        "a",
        "  type: object\n  properties:\n    ticket:\n      type: string\n",
    );
    let wrapped = wrap_import(
        &ws.join("parent"),
        "base",
        &CompileOptions::new(ws.clone()),
        &WrapOptions::default(),
    )
    .unwrap();
    let props = wrapped.params["properties"].as_object().unwrap();
    assert!(props.contains_key("ticket"));
    assert!(props.contains_key("strictness"));
    assert!(props.contains_key("focus"));
    assert_eq!(
        wrapped.import_params["strictness"],
        "{{ params.strictness }}"
    );
    assert_eq!(wrapped.import_params["focus"], "{{ params.focus }}");
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn rename_remaps_bindings() {
    let ws = workspace(
        "a",
        "  type: object\n  properties:\n    ticket:\n      type: string\n",
    );
    let mut rename = Map::new();
    rename.insert("focus".to_string(), json!("target"));
    let wrapped = wrap_import(
        &ws.join("parent"),
        "base",
        &CompileOptions::new(ws.clone()),
        &WrapOptions {
            include: None,
            exclude: vec![],
            rename,
        },
    )
    .unwrap();
    assert!(wrapped.params["properties"].get("target").is_some());
    assert!(wrapped.params["properties"].get("focus").is_none());
    assert_eq!(wrapped.import_params["focus"], "{{ params.target }}");
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn wrapper_default_satisfies_required_child_param() {
    let ws = workspace(
        "defaults",
        "  type: object\n  properties:\n    focus:\n      type: string\n      default: \"all\"\n",
    );
    let wrapped = wrap_import(
        &ws.join("parent"),
        "base",
        &CompileOptions::new(ws.clone()),
        &WrapOptions::default(),
    )
    .unwrap();
    let required = wrapped.params.get("required");
    assert!(
        required.is_none(),
        "focus has a wrapper default: {required:?}"
    );
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn wrapper_param_shadowing_the_import_is_reported() {
    let ws = workspace(
        "shadow",
        "  type: object\n  properties:\n    strictness:\n      type: integer\n",
    );
    let wrapped = wrap_import(
        &ws.join("parent"),
        "base",
        &CompileOptions::new(ws.clone()),
        &WrapOptions::default(),
    )
    .unwrap();
    assert!(
        wrapped
            .warnings
            .iter()
            .any(|w| w.contains("W_PARAM_SHADOW")),
        "{:?}",
        wrapped.warnings
    );
    let _ = fs::remove_dir_all(&ws);
}
