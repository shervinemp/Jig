//! Deterministic lint checks (SPEC.md Section 12).

use std::collections::BTreeSet;
use std::path::Path;

use regex::Regex;
use serde_json::Value;

use crate::compiler::{relative_identity, resolve_import, CompileOptions};
use crate::error::Result;
use crate::manifest::{discover_skills, load_skill};
use crate::params;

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
            if let Some(forward) = &import.forward {
                let child = load_skill(&resolve_import(&import.reference, &dir, options)?.dir)?;
                let parent_props = skill
                    .params
                    .as_ref()
                    .and_then(|schema| schema.get("properties"))
                    .and_then(Value::as_object);
                let child_props = child
                    .params
                    .as_ref()
                    .and_then(|schema| schema.get("properties"))
                    .and_then(Value::as_object);
                if let (Some(parent_props), Some(child_props)) = (parent_props, child_props) {
                    // (parent name, child name); the map form is {child: parent}.
                    let pairs: Vec<(&str, &str)> = match forward {
                        Value::Array(names) => names
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|name| (name, name))
                            .collect(),
                        Value::Object(map) => map
                            .iter()
                            .filter_map(|(child_name, parent)| {
                                parent.as_str().map(|parent| (parent, child_name.as_str()))
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    for (parent_name, child_name) in pairs {
                        if let (Some(parent_schema), Some(child_schema)) =
                            (parent_props.get(parent_name), child_props.get(child_name))
                        {
                            if params::schemas_conflict(parent_schema, child_schema) {
                                warnings.insert(format!(
                                    "W_PARAM_MISMATCH: {}: forwarded {parent_name:?} -> {alias}.{child_name} has incompatible schemas",
                                    skill.name
                                ));
                            }
                        }
                    }
                }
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
