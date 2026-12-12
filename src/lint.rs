//! Deterministic lint checks (SPEC.md Section 12).

use std::collections::BTreeSet;
use std::path::Path;

use regex::Regex;

use crate::compiler::{relative_identity, resolve_import, CompileOptions};
use crate::error::Result;
use crate::manifest::{discover_skills, load_skill};

#[derive(Clone, Debug, Default)]
struct Signals {
    json_only: bool,
    prose: bool,
    terse: bool,
    exhaustive: bool,
}

fn signals(text: &str) -> Signals {
    let json_only = Regex::new(
        r"(?i)\bjson[- ]only\b|only (?:output|return|respond with) json|output must be json",
    )
    .unwrap();
    let prose = Regex::new(r"(?i)\bprose\b|narrative|explain (?:each|every)").unwrap();
    let terse = Regex::new(r"(?i)\bterse\b|\bconcise\b|minimal (?:output|prose)").unwrap();
    let exhaustive = Regex::new(r"(?i)\bexhaustive\b|every finding|comprehensive").unwrap();
    Signals {
        json_only: json_only.is_match(text),
        prose: prose.is_match(text),
        terse: terse.is_match(text),
        exhaustive: exhaustive.is_match(text),
    }
}

fn collect(
    dir: &Path,
    root: &Path,
    options: &CompileOptions,
    stack: &mut Vec<String>,
    out: &mut Vec<(String, Signals)>,
) -> Result<()> {
    let identity = relative_identity(dir, root);
    if stack.contains(&identity) {
        return Ok(());
    }
    stack.push(identity);
    let skill = load_skill(dir)?;
    out.push((skill.name.clone(), signals(&skill.template)));
    for import in skill.imports.values() {
        let source = resolve_import(&import.reference, dir, options)?;
        collect(&source.dir, root, options, stack, out)?;
    }
    stack.pop();
    Ok(())
}

pub fn lint_workspace(root: &Path, options: &CompileOptions) -> Result<Vec<String>> {
    let mut warnings = BTreeSet::new();
    for dir in discover_skills(root)? {
        let skill = load_skill(&dir)?;
        if !skill.is_v2 {
            continue;
        }
        for (alias, import) in &skill.imports {
            let referenced = skill.template.contains(&format!("include \"{alias}\""))
                || skill.template.contains(&format!("include '{alias}'"));
            if import.mode == "inline" && !referenced {
                warnings.insert(format!(
                    "W_IMPORT_UNUSED: {}: inline import {alias:?} is never included",
                    skill.name
                ));
            }
        }
        if skill.template.contains("ctx.")
            && skill.template.contains("==")
            && !skill.template.contains("\"unknown\"")
            && !skill.template.contains("'unknown'")
        {
            warnings.insert(format!(
                "W_CTX_UNKNOWN_FALLTHROUGH: {}: ctx conditionals do not handle \"unknown\"",
                skill.name
            ));
        }

        let mut closure = Vec::new();
        let mut stack = Vec::new();
        collect(&dir, root, options, &mut stack, &mut closure)?;
        for (i, (name, sig)) in closure.iter().enumerate() {
            if sig.json_only && sig.prose {
                warnings.insert(format!(
                    "W_SKILL_CONTRADICTION: {name}: demands JSON-only output and prose in the same skill"
                ));
            }
            if sig.terse && sig.exhaustive {
                warnings.insert(format!(
                    "W_SKILL_CONTRADICTION: {name}: asks for terse and exhaustive output in the same skill"
                ));
            }
            for (other, other_sig) in closure.iter().skip(i + 1) {
                let (first, second) = if name < other {
                    (name, other)
                } else {
                    (other, name)
                };
                if (sig.json_only && other_sig.prose) || (sig.prose && other_sig.json_only) {
                    warnings.insert(format!(
                        "W_SKILL_CONTRADICTION: {first} vs {second}: JSON-only output conflicts with prose output"
                    ));
                }
                if (sig.terse && other_sig.exhaustive) || (sig.exhaustive && other_sig.terse) {
                    warnings.insert(format!(
                        "W_SKILL_CONTRADICTION: {first} vs {second}: terse output conflicts with exhaustive output"
                    ));
                }
            }
        }
    }
    Ok(warnings.into_iter().collect())
}
