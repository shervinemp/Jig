use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use skills_v2::compiler::{compile_skill, relative_identity, CompileOptions};
use skills_v2::error::{Result, SkillError};
use skills_v2::lockfile::{load as load_lockfile, save as save_lockfile, LockedSource};
use skills_v2::manifest::load_skill;

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("build") => cmd_build(&args[1..]),
        Some("lock") => cmd_lock(&args[1..]),
        Some("lint") => cmd_lint(&args[1..]),
        Some("serve") => cmd_serve(&args[1..]),
        _ => {
            eprintln!("usage: skills <build|lock|lint> [--check] [--params key=value] [--skill name] [--ctx file] [root]");
            std::process::exit(2);
        }
    }
}

struct CommonArgs {
    root: PathBuf,
    params: Map<String, Value>,
    check: bool,
    skill: Option<String>,
    ctx: Option<PathBuf>,
}

fn parse_common(args: &[String]) -> Result<CommonArgs> {
    let mut out = CommonArgs {
        root: PathBuf::from("."),
        params: Map::new(),
        check: false,
        skill: None,
        ctx: None,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => out.check = true,
            "--params" => {
                i += 1;
                let kv = args
                    .get(i)
                    .ok_or_else(|| SkillError::new("E_CLI_USAGE", "--params needs key=value"))?;
                let (key, value) = kv
                    .split_once('=')
                    .ok_or_else(|| SkillError::new("E_CLI_USAGE", "--params needs key=value"))?;
                out.params
                    .insert(key.to_string(), Value::String(value.to_string()));
            }
            "--skill" => {
                i += 1;
                out.skill = Some(
                    args.get(i)
                        .cloned()
                        .ok_or_else(|| SkillError::new("E_CLI_USAGE", "--skill needs a name"))?,
                );
            }
            "--ctx" => {
                i += 1;
                out.ctx =
                    Some(PathBuf::from(args.get(i).cloned().ok_or_else(|| {
                        SkillError::new("E_CLI_USAGE", "--ctx needs a file")
                    })?));
            }
            other => out.root = PathBuf::from(other),
        }
        i += 1;
    }
    out.root = out
        .root
        .canonicalize()
        .map_err(|e| SkillError::new("E_FS_ERROR", format!("{}: {e}", out.root.display())))?;
    Ok(out)
}

fn discover_skills(root: &Path) -> Result<Vec<PathBuf>> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        if dir.join("SKILL.md").is_file() {
            out.push(dir.to_path_buf());
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "dist" || name == "target" {
                continue;
            }
            if entry.file_type()?.is_dir() {
                walk(&entry.path(), out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, &mut out)?;
    out.sort();
    Ok(out)
}

fn display_path(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_string()
}

fn cmd_build(args: &[String]) -> Result<()> {
    let common = parse_common(args)?;
    let mut options = CompileOptions::new(common.root.clone());
    options.lockfile = load_lockfile(&common.root.join("skills.lock.json"))?;

    let host_ctx = match &common.ctx {
        Some(path) => serde_json::from_str(&fs::read_to_string(path)?)?,
        None => json!({ "ctxVersion": "2.0" }),
    };

    let mut failed = false;
    let mut compiled_any = false;
    for dir in discover_skills(&common.root)? {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Some(wanted) = &common.skill {
            if &name != wanted {
                continue;
            }
        }
        compiled_any = true;
        match compile_skill(
            &dir,
            Value::Object(common.params.clone()),
            &host_ctx,
            &options,
        ) {
            Ok(compiled) => {
                let out_dir = common.root.join("dist").join(&name);
                let md_path = out_dir.join("SKILL.md");
                if common.check {
                    let existing = fs::read_to_string(&md_path).unwrap_or_default();
                    if existing != compiled.markdown {
                        eprintln!("E_BUILD_DRIFT: {}", display_path(&md_path));
                        failed = true;
                    }
                } else {
                    fs::create_dir_all(&out_dir)?;
                    fs::write(&md_path, &compiled.markdown)?;
                    fs::write(
                        out_dir.join("provenance.json"),
                        format!("{}\n", serde_json::to_string_pretty(&compiled.provenance)?),
                    )?;
                    println!("built {}", display_path(&md_path));
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", display_path(&dir));
                failed = true;
            }
        }
    }
    if !compiled_any {
        return Err(SkillError::new("E_SKILL_NOT_FOUND", "no matching skill"));
    }
    if failed {
        std::process::exit(1);
    }
    Ok(())
}

fn cmd_lock(args: &[String]) -> Result<()> {
    let common = parse_common(args)?;
    let lock_path = common.root.join("skills.lock.json");
    let existing = load_lockfile(&lock_path)?.unwrap_or_default();

    let mut sources = BTreeMap::new();
    for dir in discover_skills(&common.root)? {
        let skill = load_skill(&dir)?;
        for import in skill.imports.values() {
            let Some(rel) = import.reference.strip_prefix("path:") else {
                eprintln!(
                    "warning: skipping non-path import in reference implementation: {}",
                    import.reference
                );
                continue;
            };
            let target = dir
                .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
                .canonicalize()
                .map_err(|e| SkillError::new("E_IMPORT_NOT_FOUND", e.to_string()))?;
            let key = format!("path:{}", relative_identity(&target, &common.root));
            let integrity = skills_v2::digest::dir_digest(&target)?;
            let version = load_skill(&target).ok().map(|s| s.version);
            sources.insert(
                key,
                LockedSource {
                    version,
                    commit: None,
                    integrity,
                },
            );
        }
    }

    let lockfile = skills_v2::lockfile::Lockfile {
        lockfile_version: 2,
        sources,
    };
    if common.check {
        if existing.lockfile_version != lockfile.lockfile_version
            || existing.sources != lockfile.sources
        {
            eprintln!("E_LOCKFILE_OUTDATED: {}", display_path(&lock_path));
            std::process::exit(1);
        }
    } else {
        save_lockfile(&lock_path, &lockfile)?;
        println!("wrote {}", display_path(&lock_path));
    }
    Ok(())
}

fn cmd_lint(args: &[String]) -> Result<()> {
    let common = parse_common(args)?;
    let mut warnings = 0;
    for dir in discover_skills(&common.root)? {
        let skill = load_skill(&dir)?;
        if !skill.is_v2 {
            continue;
        }
        for (alias, import) in &skill.imports {
            let referenced = skill.template.contains(&format!("include \"{alias}\""))
                || skill.template.contains(&format!("include '{alias}'"));
            if import.mode == "inline" && !referenced {
                println!(
                    "W_IMPORT_UNUSED: {}: inline import {alias:?} is never included",
                    skill.name
                );
                warnings += 1;
            }
        }
        let has_ctx_branch = skill.template.contains("ctx.") && skill.template.contains("==");
        if has_ctx_branch
            && !skill.template.contains("\"unknown\"")
            && !skill.template.contains("'unknown'")
        {
            println!(
                "W_CTX_UNKNOWN_FALLTHROUGH: {}: ctx conditionals do not handle \"unknown\"",
                skill.name
            );
            warnings += 1;
        }
    }
    println!("{warnings} warning(s)");
    Ok(())
}

fn cmd_serve(args: &[String]) -> Result<()> {
    let root = args
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let root = root
        .canonicalize()
        .map_err(|e| SkillError::new("E_FS_ERROR", format!("{}: {e}", root.display())))?;
    skills_v2::mcp::serve(&root)
}
