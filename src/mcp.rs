//! Minimal MCP stdio server exposing the 2-tool Meta-MCP surface (spec Section 13).

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::compiler::{compile_skill, relative_identity, CompileOptions};
use crate::digest::dir_digest;
use crate::error::{Result, SkillError};
use crate::lockfile;
use crate::manifest::{discover_skills, load_skill};

pub fn serve(root: &Path) -> Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(e) => {
                let response = json!({
                    "jsonrpc": "2.0", "id": Value::Null,
                    "error": { "code": -32700, "message": e.to_string() }
                });
                writeln!(stdout, "{response}")?;
                stdout.flush()?;
                continue;
            }
        };
        if let Some(response) = handle(root, &request)? {
            writeln!(stdout, "{response}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn session_ctx() -> &'static Mutex<Option<Value>> {
    static SESSION_CTX: OnceLock<Mutex<Option<Value>>> = OnceLock::new();
    SESSION_CTX.get_or_init(|| Mutex::new(None))
}

fn handle(root: &Path, request: &Value) -> Result<Option<Value>> {
    let Some(id) = request.get("id").cloned() else {
        return Ok(None); // notification
    };
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    if let Some(session) = params
        .get("_meta")
        .and_then(|meta| meta.get("skillbuild/session-ctx"))
    {
        *session_ctx().lock().unwrap_or_else(|e| e.into_inner()) = Some(session.clone());
    }
    let response = match method {
        "initialize" => {
            let supported = ["2025-06-18", "2025-03-26", "2024-11-05"];
            let requested = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let version = if supported.contains(&requested) {
                requested
            } else {
                "2025-06-18"
            };
            ok_response(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "skillbuild", "version": env!("CARGO_PKG_VERSION") }
                }),
            )
        }
        "ping" => ok_response(id, json!({})),
        "tools/list" => ok_response(id, json!({ "tools": tool_definitions() })),
        "tools/call" => match call_tool(root, &params) {
            Ok(result) => ok_response(id, result),
            Err(e) => ok_response(
                id,
                json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string(&json!({
                            "error": { "code": e.code, "message": e.message, "path": e.path }
                        })).unwrap_or_default()
                    }],
                    "isError": true
                }),
            ),
        },
        other => json!({
            "jsonrpc": "2.0", "id": id,
            "error": { "code": -32601, "message": format!("method not found: {other}") }
        }),
    };
    Ok(Some(response))
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "search_skills",
            "description": "Search available skills by name, description, or tags. Returns names, versions, param summaries, token estimates, and trust levels.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Natural-language or keyword query." },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50, "default": 10 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "load_skill",
            "description": "Compile and load a skill by name with typed params. Returns the compiled Markdown and metadata.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "params": { "type": "object" },
                    "version": { "type": "string", "description": "Optional pin; must match the resolved version." }
                },
                "required": ["name"],
                "additionalProperties": false
            }
        }
    ])
}

fn call_tool(root: &Path, params: &Value) -> Result<Value> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let host_ctx = session_ctx()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| json!({ "ctxVersion": "1.0" }));
    match name {
        "search_skills" => {
            let results = search_skills(root, &args)?;
            Ok(json!({
                "content": [{ "type": "text", "text": serde_json::to_string_pretty(&results)? }]
            }))
        }
        "load_skill" => load_skill_tool(root, &args, &host_ctx),
        other => Err(SkillError::new(
            "E_TOOL_UNKNOWN",
            format!("unknown tool {other:?}"),
        )),
    }
}

fn param_summary(params: &Option<Value>) -> Value {
    let mut out = Vec::new();
    if let Some(Value::Object(schema)) = params {
        if let Some(Value::Object(props)) = schema.get("properties") {
            let required: Vec<String> = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            for (name, sub) in props {
                let mut entry = json!({
                    "name": name,
                    "type": sub.get("type").and_then(Value::as_str).unwrap_or("any"),
                    "required": required.contains(name),
                });
                if let Some(values) = sub.get("enum") {
                    entry["enum"] = values.clone();
                }
                out.push(entry);
            }
        }
    }
    Value::Array(out)
}

fn trust_for_dir(dir: &Path, root: &Path, lock: Option<&lockfile::Lockfile>) -> Result<String> {
    let key = format!("path:{}", relative_identity(dir, root));
    let digest = dir_digest(dir)?;
    if let Some(lock) = lock {
        if let Some(entry) = lock.sources.get(&key) {
            if entry.integrity == digest {
                return Ok("verified".to_string());
            }
        }
    }
    Ok("unverified".to_string())
}

fn search_skills(root: &Path, args: &Value) -> Result<Value> {
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .min(50) as usize;
    let tags: Vec<String> = args
        .get("tags")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_lowercase)
                .collect()
        })
        .unwrap_or_default();
    let lock = lockfile::load(&root.join("skillbuild.lock.json"))?;

    let mut results = Vec::new();
    for dir in discover_skills(root)? {
        let skill = load_skill(&dir)?;
        let haystack =
            format!("{} {} {}", skill.name, skill.description, dir.display()).to_lowercase();
        if !query.is_empty() && !query.split_whitespace().all(|term| haystack.contains(term)) {
            continue;
        }
        if !tags.is_empty() && !tags.iter().all(|tag| haystack.contains(tag)) {
            continue;
        }
        let score = if query.is_empty() || skill.name.to_lowercase().contains(&query) {
            1.0
        } else {
            0.5
        };
        results.push(json!({
            "name": skill.name,
            "description": skill.description,
            "version": skill.version,
            "params": param_summary(&skill.params),
            "tokenEstimate": skill.template.chars().count() / 4,
            "score": score,
            "trust": trust_for_dir(&dir, root, lock.as_ref())?,
        }));
    }
    results.sort_by(|a, b| {
        let sa = a["score"].as_f64().unwrap_or(0.0);
        let sb = b["score"].as_f64().unwrap_or(0.0);
        sb.partial_cmp(&sa)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                a["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["name"].as_str().unwrap_or(""))
            })
    });
    results.truncate(limit);
    Ok(Value::Array(results))
}

fn load_skill_tool(root: &Path, args: &Value, host_ctx: &Value) -> Result<Value> {
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| SkillError::new("E_PARAM_INVALID", "load_skill requires a name"))?;
    let dir = discover_skills(root)?
        .into_iter()
        .find(|d| {
            d.file_name()
                .map(|n| n.to_string_lossy() == name)
                .unwrap_or(false)
        })
        .ok_or_else(|| SkillError::new("E_SKILL_NOT_FOUND", format!("no skill named {name:?}")))?;
    let skill = load_skill(&dir)?;
    let lock = lockfile::load(&root.join("skillbuild.lock.json"))?;
    if let Some(pin) = args.get("version").and_then(Value::as_str) {
        let key = format!("path:{}", relative_identity(&dir, root));
        let resolved = lock
            .as_ref()
            .and_then(|l| l.sources.get(&key))
            .and_then(|e| e.version.clone())
            .unwrap_or_else(|| skill.version.clone());
        if pin != resolved {
            return Err(SkillError::new(
                "E_VERSION_PIN_MISMATCH",
                format!("pinned {pin}, resolved {resolved}"),
            ));
        }
    }
    let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
    let mut options = CompileOptions::new(root.to_path_buf());
    options.lockfile = lock;
    let compiled = compile_skill(&dir, params, host_ctx, &options)?;
    Ok(json!({
        "content": [{ "type": "text", "text": compiled.markdown }],
        "structuredContent": {
            "meta": {
                "version": skill.version,
                "source": format!("path:{}", relative_identity(&dir, root)),
                "tokenEstimate": compiled.markdown.chars().count() / 4,
                "imports": compiled.provenance.get("imports").cloned().unwrap_or_else(|| json!([])),
            }
        }
    }))
}
