//! Static ctx contract: default dictionary and host-payload negotiation
//! (spec Section 6.2).

use serde_json::{json, Map, Value};

pub fn default_ctx() -> Value {
    json!({
        "ctxVersion": "1.0",
        "model": {
            "reasoning_tier": "unknown",
            "context_tier": "unknown",
            "id": "unknown"
        },
        "workspace": {
            "languages": [],
            "frameworks": [],
            "package_managers": [],
            "has_git": false
        },
        "env": {
            "runtime": "unknown",
            "network": "unknown",
            "trust": "unknown"
        },
        "locale": "unknown",
        "capabilities": {
            "tools": [],
            "subagents": false,
            "mcp_prompts": false
        }
    })
}

#[derive(Debug)]
pub struct ResolvedCtx {
    pub ctx: Value,
    pub defaulted: Vec<String>,
    pub dropped: Vec<String>,
}

pub fn resolve_ctx(host: &Value) -> ResolvedCtx {
    let mut defaulted = Vec::new();
    let mut dropped = Vec::new();
    let ctx = walk(&default_ctx(), Some(host), "", &mut defaulted, &mut dropped);
    ResolvedCtx {
        ctx,
        defaulted,
        dropped,
    }
}

fn walk(
    default: &Value,
    host: Option<&Value>,
    path: &str,
    defaulted: &mut Vec<String>,
    dropped: &mut Vec<String>,
) -> Value {
    match default {
        Value::Object(default_map) => {
            let host_map = host.and_then(Value::as_object);
            let mut out = Map::new();
            for (key, default_value) in default_map {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match host_map.and_then(|m| m.get(key)) {
                    Some(host_value) => {
                        out.insert(
                            key.clone(),
                            walk(
                                default_value,
                                Some(host_value),
                                &child_path,
                                defaulted,
                                dropped,
                            ),
                        );
                    }
                    None => {
                        out.insert(key.clone(), default_value.clone());
                        defaulted.push(child_path);
                    }
                }
            }
            if let Some(host_map) = host_map {
                for key in host_map.keys() {
                    if !default_map.contains_key(key) {
                        dropped.push(if path.is_empty() {
                            key.clone()
                        } else {
                            format!("{path}.{key}")
                        });
                    }
                }
            }
            Value::Object(out)
        }
        Value::Array(_) => host.cloned().unwrap_or_else(|| default.clone()),
        _ => match host {
            Some(h) if std::mem::discriminant(h) == std::mem::discriminant(default) => h.clone(),
            _ => {
                defaulted.push(path.to_string());
                default.clone()
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_defaults_and_ignores_unknown() {
        let host = json!({"ctxVersion": "1.1", "model": {"reasoning_tier": "high"}, "future": 1});
        let resolved = resolve_ctx(&host);
        assert_eq!(resolved.ctx["model"]["reasoning_tier"], "high");
        assert_eq!(resolved.ctx["model"]["context_tier"], "unknown");
        assert_eq!(resolved.ctx["ctxVersion"], "1.1");
        assert!(resolved
            .defaulted
            .contains(&"model.context_tier".to_string()));
        assert!(resolved.dropped.contains(&"future".to_string()));
    }

    #[test]
    fn empty_host_gets_full_defaults() {
        let resolved = resolve_ctx(&json!({}));
        assert_eq!(resolved.ctx["workspace"]["has_git"], false);
        assert_eq!(resolved.ctx["ctxVersion"], "1.0");
    }
}
