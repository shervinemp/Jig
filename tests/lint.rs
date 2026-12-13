//! Lint detectors over a skill closure.

use std::fs;
use std::path::Path;

use skillbuild::compiler::CompileOptions;
use skillbuild::lint;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("skillbuild-lint-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn root_with_import(ws: &Path, template: &str) {
    let root = ws.join("root");
    write(
        &root.join("SKILL.md"),
        "---\nname: root\ndescription: t\n---\nfallback\n",
    );
    write(
        &root.join("skillbuild.yaml"),
        "name: root\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\nimports:\n  child:\n    ref: \"path:../child\"\n    mode: inline\n",
    );
    write(&root.join("SKILL.tmpl.md"), template);
    let child = ws.join("child");
    write(
        &child.join("SKILL.md"),
        "---\nname: child\ndescription: t\n---\nExplain every finding in prose.\n",
    );
}

#[test]
fn contradiction_between_root_and_import_is_reported() {
    let ws = temp_dir("contradiction");
    root_with_import(&ws, "Output must be JSON only.\n{% include \"child\" %}\n");
    let warnings = lint::lint_workspace(&ws, &CompileOptions::new(ws.clone())).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("W_SKILL_CONTRADICTION") && w.contains("JSON-only")),
        "{warnings:?}"
    );
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn unused_inline_import_is_reported() {
    let ws = temp_dir("unused");
    root_with_import(&ws, "no include here\n");
    let warnings = lint::lint_workspace(&ws, &CompileOptions::new(ws.clone())).unwrap();
    assert!(
        warnings.iter().any(|w| w.contains("W_IMPORT_UNUSED")),
        "{warnings:?}"
    );
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn ctx_unknown_fallthrough_is_reported() {
    let ws = temp_dir("ctx");
    let dir = ws.join("s");
    write(
        &dir.join("SKILL.md"),
        "---\nname: s\ndescription: t\n---\nfallback\n",
    );
    write(
        &dir.join("skillbuild.yaml"),
        "name: s\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\n",
    );
    write(
        &dir.join("SKILL.tmpl.md"),
        "{% if ctx.model.reasoning_tier == \"high\" %}x{% endif %}\n",
    );
    let warnings = lint::lint_workspace(&ws, &CompileOptions::new(ws.clone())).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("W_CTX_UNKNOWN_FALLTHROUGH")),
        "{warnings:?}"
    );
    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn forwarded_param_schema_mismatch_is_reported() {
    let ws = temp_dir("forward");
    let root = ws.join("root");
    write(
        &root.join("SKILL.md"),
        "---\nname: root\ndescription: t\n---\nfallback\n",
    );
    write(
        &root.join("skillbuild.yaml"),
        "name: root\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\nparams:\n  type: object\n  properties:\n    severity:\n      type: string\nimports:\n  child:\n    ref: \"path:../child\"\n    mode: inline\n    forward: [severity]\n",
    );
    write(&root.join("SKILL.tmpl.md"), "{% include \"child\" %}\n");
    let child = ws.join("child");
    write(
        &child.join("SKILL.md"),
        "---\nname: child\ndescription: t\n---\nfallback\n",
    );
    write(
        &child.join("skillbuild.yaml"),
        "name: child\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\nparams:\n  type: object\n  properties:\n    severity:\n      type: integer\n",
    );
    write(
        &child.join("SKILL.tmpl.md"),
        "severity {{ params.severity }}\n",
    );
    let warnings = lint::lint_workspace(&ws, &CompileOptions::new(ws.clone())).unwrap();
    assert!(
        warnings.iter().any(|w| w.contains("W_PARAM_MISMATCH")),
        "{warnings:?}"
    );
    let _ = fs::remove_dir_all(&ws);
}
