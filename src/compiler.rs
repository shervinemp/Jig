//! Deterministic compiler pipeline (spec Sections 1-7).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::ctx::{resolve_ctx, ResolvedCtx};
use crate::digest::dir_digest;
use crate::error::{Result, SkillError};
use crate::lockfile::Lockfile;
use crate::manifest::{load_skill, Skill};
use crate::params::{apply_defaults, check_schema, validate, validate_defaults};
use crate::template::render_template;

const MAX_IMPORTS: usize = 32;
const WARN_TOKENS: usize = 5_000;
const MAX_TOKENS: usize = 32_000;

#[derive(Clone)]
pub struct CompileOptions {
    pub workspace_root: PathBuf,
    pub lockfile: Option<Lockfile>,
    pub strict_trust: bool,
    pub max_depth: usize,
}

impl CompileOptions {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self {
            workspace_root,
            lockfile: None,
            strict_trust: false,
            max_depth: 3,
        }
    }
}

#[derive(Debug)]
pub struct Compiled {
    pub markdown: String,
    pub provenance: Value,
}

pub fn relative_identity(path: &Path, root: &Path) -> String {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    match path.strip_prefix(&root) {
        Ok(rel) => rel
            .components()
            .filter_map(|c| match c {
                std::path::Component::Normal(n) => Some(n.to_string_lossy().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().to_string(),
    }
}

fn canonicalize(text: &str) -> String {
    let normalized: String = text.nfc().collect();
    let lf = normalized.replace("\r\n", "\n").replace('\r', "\n");
    format!("{}\n", lf.trim_end())
}

fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn resolve_reference(reference: &str, declaring: &Path, root: &Path) -> Result<PathBuf> {
    let Some(rel) = reference.strip_prefix("path:") else {
        return Err(SkillError::new(
            "E_REF_UNSUPPORTED",
            format!("reference implementation supports path: imports only: {reference}"),
        ));
    };
    let joined = declaring.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    let canonical = joined
        .canonicalize()
        .map_err(|e| SkillError::new("E_IMPORT_NOT_FOUND", format!("{}: {e}", joined.display())))?;
    let root = root
        .canonicalize()
        .map_err(|e| SkillError::new("E_FS_ERROR", format!("{}: {e}", root.display())))?;
    if !canonical.starts_with(&root) {
        return Err(SkillError::new(
            "E_PATH_ESCAPE",
            format!(
                "{} escapes the workspace root {}",
                canonical.display(),
                root.display()
            ),
        ));
    }
    Ok(canonical)
}

fn trust_for(target: &Path, options: &CompileOptions) -> Result<String> {
    let key = format!(
        "path:{}",
        relative_identity(target, &options.workspace_root)
    );
    let digest = dir_digest(target)?;
    if let Some(lockfile) = &options.lockfile {
        if let Some(entry) = lockfile.sources.get(&key) {
            if entry.integrity == digest {
                return Ok("verified".to_string());
            }
        }
    }
    Ok("unverified".to_string())
}

fn references_include(template: &str, alias: &str) -> bool {
    template.contains(&format!("include \"{alias}\""))
        || template.contains(&format!("include '{alias}'"))
}

fn ctx_major(version: &str) -> u64 {
    version
        .split('.')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

pub fn compile_skill(
    skill_dir: &Path,
    params: Value,
    host_ctx: &Value,
    options: &CompileOptions,
) -> Result<Compiled> {
    let skill = load_skill(skill_dir)?;
    let options_owned = {
        let mut clone = options.clone();
        clone.strict_trust = clone.strict_trust || skill.strict_trust;
        clone
    };
    let options = &options_owned;
    let ResolvedCtx {
        ctx,
        defaulted,
        dropped,
    } = resolve_ctx(host_ctx);
    if skill.is_v2 {
        if let Some(min) = &skill.ctx_req {
            let host_version = ctx.get("ctxVersion").and_then(Value::as_str).unwrap_or("?");
            if ctx_major(host_version) < ctx_major(min) {
                if skill.ctx_fallback == "degrade" {
                    eprintln!(
                        "warning: skill requires ctx {min}, host provides {host_version}; degrading"
                    );
                } else {
                    return Err(SkillError::new(
                        "E_CTX_TOO_OLD",
                        format!("skill requires ctx {min}, host provides {host_version}"),
                    ));
                }
            }
        }
    }
    let mut params = params;
    if skill.is_v2 {
        if let Some(schema) = &skill.params {
            check_schema(schema, "params")?;
            validate_defaults(schema, "params")?;
            params = apply_defaults(schema, &params);
            validate(schema, &params, "params")?;
        }
    }
    let mut root_tools = skill.allowed_tools.clone();
    root_tools.sort();
    root_tools.dedup();
    let mut provenance_imports = Vec::new();
    let mut stack = Vec::new();
    let markdown = compile_node(
        &skill,
        &params,
        &ctx,
        &mut stack,
        0,
        options,
        &mut provenance_imports,
        &root_tools,
    )?;
    let markdown = canonicalize(&markdown);
    let tokens = markdown.chars().count() / 4;
    if tokens > MAX_TOKENS {
        return Err(SkillError::new(
            "E_TOKEN_BUDGET",
            format!("compiled output is ~{tokens} tokens, above the {MAX_TOKENS} hard cap"),
        ));
    }
    if tokens > WARN_TOKENS {
        eprintln!("warning: W_TOKEN_BUDGET: compiled output is ~{tokens} tokens");
    }
    let ctx_json = serde_json::to_string(&ctx).unwrap_or_default();
    let provenance = json!({
        "compiler": format!("skills-v2 {}", env!("CARGO_PKG_VERSION")),
        "format": skill.format.clone().unwrap_or_else(|| "1.0".to_string()),
        "ctxVersion": ctx.get("ctxVersion").cloned().unwrap_or(Value::Null),
        "ctxHash": format!("sha256:{}", sha256_hex(&ctx_json)),
        "defaultedCtxFields": defaulted,
        "droppedCtxFields": dropped,
        "params": params,
        "imports": provenance_imports,
    });
    Ok(Compiled {
        markdown,
        provenance,
    })
}

#[allow(clippy::too_many_arguments)]
fn compile_node(
    skill: &Skill,
    params: &Value,
    ctx: &Value,
    stack: &mut Vec<String>,
    depth: usize,
    options: &CompileOptions,
    provenance: &mut Vec<Value>,
    root_tools: &[String],
) -> Result<String> {
    let identity = relative_identity(&skill.dir, &options.workspace_root);
    if stack.contains(&identity) {
        return Err(SkillError::new(
            "E_IMPORT_CYCLE",
            format!("import cycle at {identity}"),
        ));
    }
    if depth > options.max_depth {
        return Err(SkillError::new(
            "E_IMPORT_DEPTH",
            format!("import depth exceeds {}", options.max_depth),
        ));
    }
    if skill.imports.len() > MAX_IMPORTS {
        return Err(SkillError::new(
            "E_LIMIT_EXCEEDED",
            format!(
                "{} imports, above the {MAX_IMPORTS} limit",
                skill.imports.len()
            ),
        ));
    }
    stack.push(identity);

    let scope = json!({ "params": params, "ctx": ctx });
    let mut includes: HashMap<String, String> = HashMap::new();
    let mut lazy: Vec<(String, Option<String>, String)> = Vec::new();

    for (alias, import) in &skill.imports {
        let target = resolve_reference(&import.reference, &skill.dir, &options.workspace_root)?;
        let child = load_skill(&target)?;
        for tool in &child.allowed_tools {
            if !root_tools.contains(tool) {
                return Err(SkillError::new(
                    "E_TOOL_ESCALATION",
                    format!(
                        "import {alias:?} requires tool {tool:?}, not granted by the root skill"
                    ),
                ));
            }
        }

        let mut child_params = Value::Object(Map::new());
        if let Some(Value::Object(bound)) = &import.params {
            let mut rendered = Map::new();
            for (key, value) in bound {
                let out = match value {
                    Value::String(s) => Value::String(render_template(s, &scope, &HashMap::new())?),
                    other => other.clone(),
                };
                rendered.insert(key.clone(), out);
            }
            child_params = Value::Object(rendered);
        }
        if child.is_v2 {
            if let Some(schema) = &child.params {
                check_schema(schema, &format!("imports.{alias}.params"))?;
                validate_defaults(schema, &format!("imports.{alias}.params"))?;
                child_params = apply_defaults(schema, &child_params);
                validate(schema, &child_params, &format!("imports.{alias}.params"))?;
            }
        }

        let trust = trust_for(&target, options)?;
        let mut mode = import.mode.clone();
        if mode == "inline" && trust != "verified" {
            if options.strict_trust {
                return Err(SkillError::new(
                    "E_TRUST_UNVERIFIED",
                    format!("import {alias:?} is not verified"),
                ));
            }
            mode = "lazy".to_string();
            eprintln!("warning: W_IMPORT_DOWNGRADED: {alias} is unverified; loading lazily");
            if references_include(&skill.template, alias) {
                includes.insert(
                    alias.clone(),
                    format!(
                        "<!-- skill-import: {alias} downgraded (unverified); load with load_skill(name=\"{alias}\") -->"
                    ),
                );
            }
        }
        let precedence = import
            .precedence
            .clone()
            .unwrap_or_else(|| skill.precedence.clone());

        if mode == "inline" {
            let content = compile_node(
                &child,
                &child_params,
                ctx,
                stack,
                depth + 1,
                options,
                provenance,
                root_tools,
            )?;
            includes.insert(
                alias.clone(),
                format!(
                    "<!-- skill-import: {alias} ({version}) trust: {trust} | precedence: {precedence} -->\n{inner}\n<!-- end-skill-import: {alias} -->\n",
                    version = child.version,
                    inner = content.trim_end()
                ),
            );
        } else {
            lazy.push((
                alias.clone(),
                if child.is_v2 {
                    Some(child.version.clone())
                } else {
                    None
                },
                import.reference.clone(),
            ));
        }

        provenance.push(json!({
            "alias": alias,
            "ref": import.reference,
            "version": child.version,
            "trust": trust,
            "mode": mode,
            "precedence": precedence,
        }));
    }

    let mut body = render_template(&skill.template, &scope, &includes)?;

    for (alias, content) in &includes {
        if !references_include(&skill.template, alias) {
            append_section(&mut body, content);
        }
    }
    if !lazy.is_empty() {
        let mut section = String::from("<!-- available-lazy-imports -->\n");
        for (alias, version, reference) in &lazy {
            match version {
                Some(version) => section.push_str(&format!(
                    "- `{alias}` (`{reference}` @ {version}): call `load_skill(name=\"{alias}\")` when needed.\n"
                )),
                None => section.push_str(&format!(
                    "- `{alias}` (`{reference}`): call `load_skill(name=\"{alias}\")` when needed.\n"
                )),
            }
        }
        append_section(&mut body, &section);
    }

    stack.pop();
    Ok(body)
}

fn append_section(body: &mut String, section: &str) {
    let trimmed = body.trim_end().to_string();
    body.clear();
    body.push_str(&trimmed);
    body.push_str("\n\n");
    body.push_str(section);
}
