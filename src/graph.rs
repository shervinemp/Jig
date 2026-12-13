//! Requirement graph: which skills require which locked sources (read-only).
//!
//! This is an audit view over existing data - manifests plus the lockfile -
//! not a resolution step. Nothing is written and no lock entry is updated.

use std::collections::BTreeSet;
use std::path::Path;

use crate::compiler::{resolve_import, CompileOptions};
use crate::error::Result;
use crate::lockfile::Lockfile;
use crate::manifest::{discover_skills, load_skill};

/// One import declaration, attributed to the skill that declares it.
#[derive(Clone, Debug)]
pub struct Requirement {
    /// Canonical source identity, matching a lockfile key.
    pub source: String,
    /// Locked version when the source is versioned (git), else `None`.
    pub version: Option<String>,
    /// Name of the declaring skill.
    pub skill: String,
    pub alias: String,
    /// The declared reference, as written in the manifest.
    pub reference: String,
    pub mode: String,
}

/// Walk every skill in the workspace and record each import declaration
/// against its resolved source identity. When `options.lockfile` is set, git
/// sources resolve at their pinned commits (like `build`), so the graph shows
/// what a build would actually use.
pub fn graph_workspace(root: &Path, options: &CompileOptions) -> Result<Vec<Requirement>> {
    let mut out = Vec::new();
    for dir in discover_skills(root)? {
        let skill = load_skill(&dir)?;
        for (alias, import) in &skill.imports {
            let source = resolve_import(&import.reference, &dir, options)?;
            let version = options
                .lockfile
                .as_ref()
                .and_then(|lock| lock.sources.get(&source.identity))
                .and_then(|entry| entry.version.clone())
                .or_else(|| source.version.clone());
            out.push(Requirement {
                source: source.identity,
                version,
                skill: skill.name.clone(),
                alias: alias.clone(),
                reference: import.reference.clone(),
                mode: import.mode.clone(),
            });
        }
    }
    out.sort_by(|a, b| (&a.source, &a.skill, &a.alias).cmp(&(&b.source, &b.skill, &b.alias)));
    Ok(out)
}

/// Locked sources no workspace skill references any more (stale entries).
pub fn unreferenced<'a>(lock: &'a Lockfile, requirements: &[Requirement]) -> Vec<&'a String> {
    let used: BTreeSet<&str> = requirements.iter().map(|r| r.source.as_str()).collect();
    lock.sources
        .keys()
        .filter(|key| !used.contains(key.as_str()))
        .collect()
}
