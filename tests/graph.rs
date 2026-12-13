//! Requirement graph over manifests and the lockfile.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use skillbuild::compiler::CompileOptions;
use skillbuild::graph;
use skillbuild::lockfile::{self, LockedSource, Lockfile};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("skillbuild-graph-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn groups_requirements_and_reports_unreferenced() {
    let ws = temp_dir("groups");
    let root = ws.join("root");
    write(
        &root.join("SKILL.md"),
        "---\nname: root\ndescription: t\n---\nfallback\n",
    );
    write(
        &root.join("skillbuild.yaml"),
        "name: root\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\nimports:\n  child:\n    ref: \"path:../child\"\n    mode: inline\n  shared:\n    ref: \"path:../shared\"\n    mode: lazy\n",
    );
    for name in ["child", "shared"] {
        let dir = ws.join(name);
        write(
            &dir.join("SKILL.md"),
            &format!("---\nname: {name}\ndescription: t\n---\nbody\n"),
        );
    }
    // A second requirer of the same source.
    write(
        &ws.join("child").join("skillbuild.yaml"),
        "name: child\ndescription: t\nversion: \"1.0.0\"\nformat: \"1.0\"\nimports:\n  shared:\n    ref: \"path:../shared\"\n    mode: inline\n",
    );

    let entry = |integrity: &str| LockedSource {
        version: None,
        commit: None,
        integrity: integrity.to_string(),
    };
    let mut sources = BTreeMap::new();
    sources.insert("path:shared".to_string(), entry("sha256-shared"));
    sources.insert("path:stale".to_string(), entry("sha256-stale"));
    lockfile::save(
        &ws.join("skillbuild.lock.json"),
        &Lockfile {
            lockfile_version: 2,
            sources,
        },
    )
    .unwrap();

    let mut options = CompileOptions::new(ws.clone());
    options.lockfile = lockfile::load(&ws.join("skillbuild.lock.json")).unwrap();
    let requirements = graph::graph_workspace(&ws, &options).unwrap();

    assert_eq!(
        requirements
            .iter()
            .filter(|r| r.source == "path:shared")
            .count(),
        2,
        "{requirements:?}"
    );
    assert!(requirements.iter().any(|r| r.source == "path:child"
        && r.skill == "root"
        && r.alias == "child"
        && r.mode == "inline"));
    assert!(requirements
        .iter()
        .any(|r| r.skill == "child" && r.alias == "shared"));

    let unreferenced = graph::unreferenced(options.lockfile.as_ref().unwrap(), &requirements);
    let unreferenced: Vec<&str> = unreferenced.iter().map(|s| s.as_str()).collect();
    assert_eq!(unreferenced, vec!["path:stale"]);

    let _ = fs::remove_dir_all(&ws);
}
