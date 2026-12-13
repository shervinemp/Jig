//! Runs the golden-vector conformance fixtures under `spec/conformance/`.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use skillbuild::compiler::{compile_skill, CompileOptions};
use skillbuild::lockfile;

fn fixture_dirs(base: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(base)
        .unwrap()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.is_dir() && path.join("case.yaml").is_file()).then_some(path)
        })
        .collect();
    dirs.sort();
    dirs
}

fn read_case(dir: &Path) -> Value {
    let text = fs::read_to_string(dir.join("case.yaml")).unwrap();
    let yaml: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).unwrap();
    serde_json::to_value(yaml).unwrap()
}

fn run_case(dir: &Path) -> Result<(), String> {
    let case = read_case(dir);
    let skill_name = case["skill"].as_str().ok_or("case.yaml: skill missing")?;
    let params = case.get("params").cloned().unwrap_or_else(|| json!({}));

    let workspace = dir
        .join("input")
        .join("workspace")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let ctx: Value = match fs::read_to_string(dir.join("ctx.json")) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string())?,
        Err(_) => json!({ "ctxVersion": "1.0" }),
    };

    let mut options = CompileOptions::new(workspace.clone());
    options.lockfile =
        lockfile::load(&workspace.join("skillbuild.lock.json")).map_err(|e| e.to_string())?;

    let result = compile_skill(&workspace.join(skill_name), params.clone(), &ctx, &options);
    match case["expect"].as_str().unwrap_or("ok") {
        "ok" => {
            let compiled = result.map_err(|e| format!("unexpected error: {e}"))?;
            let second = compile_skill(&workspace.join(skill_name), params, &ctx, &options)
                .map_err(|e| format!("unexpected error on second compile: {e}"))?;
            if second.markdown != compiled.markdown {
                return Err("output is not deterministic across two compiles".to_string());
            }
            let path = dir.join("expected").join("output.md");
            let expected = fs::read_to_string(&path)
                .map_err(|e| format!("{e}\n--- actual ---\n{}", compiled.markdown))?;
            let expected = expected.replace("\r\n", "\n");
            if expected != compiled.markdown {
                return Err(format!(
                    "output mismatch\n--- expected ---\n{expected}\n--- actual ---\n{}",
                    compiled.markdown
                ));
            }
            Ok(())
        }
        "error" => {
            let error = result
                .err()
                .ok_or("expected an error, compilation succeeded")?;
            let path = dir.join("expected").join("error.json");
            let expected: Value =
                serde_json::from_str(&fs::read_to_string(&path).map_err(|_| {
                    format!(
                        "expected error {} ({:?}), no error.json",
                        error.code, error.path
                    )
                })?)
                .map_err(|e| e.to_string())?;
            if expected["code"] != Value::String(error.code.to_string()) {
                return Err(format!(
                    "error code: expected {}, got {}",
                    expected["code"], error.code
                ));
            }
            if let Some(expected_path) = expected.get("path").and_then(Value::as_str) {
                if Some(expected_path) != error.path.as_deref() {
                    return Err(format!(
                        "error path: expected {expected_path}, got {:?}",
                        error.path
                    ));
                }
            }
            Ok(())
        }
        other => Err(format!("case.yaml: unknown expect {other:?}")),
    }
}

#[test]
fn conformance_fixtures() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("spec")
        .join("conformance");
    let dirs = fixture_dirs(&base);
    assert!(
        dirs.len() >= 5,
        "expected at least 5 conformance fixtures, found {}",
        dirs.len()
    );
    let mut failures = Vec::new();
    for dir in &dirs {
        if let Err(message) = run_case(dir) {
            failures.push(format!(
                "{}: {message}",
                dir.file_name().unwrap().to_string_lossy()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "conformance failures:\n{}",
        failures.join("\n\n")
    );
}
