# Skills v2

**Composable, verifiable agent skills.** A deterministic compiler for a strict
superset of the [Agent Skills](https://agentskills.io) format: a plain `SKILL.md`
keeps working everywhere; add a sidecar when you need parameters, imports,
integrity, or a server.

- **v1 compatible** - every v2 skill is a valid v1 skill; v1 tools simply ignore
  the sidecar.
- **Composable** - import shared skills inline or lazily, forward params, pin git
  sources in a lockfile.
- **Deterministic** - the same inputs produce byte-identical output (asserted in
  tests), with per-import provenance.
- **Verifiable** - canonical directory digests, Ed25519 signatures, explicit
  trust rules.
- **Servable** - a built-in MCP server (`search_skills` / `load_skill`).
- **Small** - one Rust binary, 8 runtime dependencies, no runtime.

> **Naming note:** "Skills v2" is a working name for an independent, draft superset
> profile of the agentskills.io format. It is not an official version of the Agent
> Skills standard and is not endorsed by its maintainers. "v1" in these documents
> refers to the published agentskills.io format; "v2" refers to this profile.

## 60-second quickstart

```powershell
cargo build --release          # binary at target/release/skills
skills init my-skill          # v1-valid SKILL.md + skill.v2.yaml
skills build my-skill         # compiles to my-skill/dist/my-skill/SKILL.md
skills serve .                # MCP stdio server over the workspace
```

`skills init` scaffolds a skill that builds immediately. Edit `SKILL.md` (or add
`SKILL.tmpl.md` for a v2 template), declare params in `skill.v2.yaml`, and re-run
`skills build`.

## Contents

- `docs/GUIDE.md` - the practical guide: concepts, quick start, templates, ctx,
  imports, lockfile, trust, MCP serving, worked examples, troubleshooting, FAQ.
- `CRITIQUE.md` - audit of the original "Designing Skills v2" proposal and its 2.0-rc1
  spec, with severity ratings and remedies.
- `SPEC.md` - the complete v2.1 specification (consolidated; supersedes 2.0-rc1).
- `spec/schemas/` - JSON Schemas for `skill.v2.yaml`, the static `ctx` payload, and
  `skills.lock.json`.
- `spec/conformance/` - conformance fixture format and required coverage.
- `examples/` - a worked multi-skill workspace: `api-security-audit` imports
  `owasp-api` inline (with bound params) and `sarif-output` lazily.
- `src/` - the reference compiler in Rust (single static binary, no runtime).

## Reference compiler

```
cargo build --release
cargo test
```

CLI (binary name `skills`; `skills help <command>` explains each one):

```
skills init   my-skill                                  # scaffold a new skill
skills lock   examples                                  # write examples/skills.lock.json
skills lock   examples --check                          # fail if the lockfile is stale
skills build  examples --skill owasp-api                 # compile one skill to examples/dist
skills build  examples --skill api-security-audit --params framework=fastapi
skills build  examples --skill api-security-audit --params framework=fastapi --check
skills lint   examples
skills verify examples                                  # signatures + directory digests
skills ci     examples --skill owasp-api                 # lock --check + verify + build --check
skills wrap   examples/api-security-audit --import owasp --rename strictness=severity
skills serve  examples                                  # MCP stdio server (search_skills, load_skill)
```

Options: `--check`, `--params key=value` (repeatable), `--skill name`, `--ctx file.json`,
`--help`, `--version`.

Implemented: manifest loading, params defaults/validation, ctx defaults and
negotiation, `path:` imports (inline/lazy, DAG cycle and depth checks, trust
verification against the lockfile, inline downgrade for unverified imports with
quarantine placeholders, tool-permission monotonicity), the restricted template engine,
canonical output, provenance, the canonical directory digest, and a 2-tool MCP stdio
server (`serve`).

Ecosystem compatibility is test-enforced, not just claimed: the template subset is
differentially tested against Jinja2 (`minijinja`) with every divergence pinned, params
against JSON Schema Draft 2020-12 (`jsonschema`), manifest versions against SemVer, and
every `SKILL.md` against the agentskills.io v1 frontmatter rules. These are dev-only
dependencies - the shipped binary uses neither Jinja nor a full JSON Schema validator.

Known limits of the reference implementation: `git:` resolution requires `git` on PATH
(tested against a local remote); contradiction lint covers output-format and verbosity
conflicts only (tool and severity-threshold detectors are not implemented); signatures
are verified but there is no signing command.

## Status

Design phase with a working reference compiler covering the deterministic core.

## License

Apache-2.0. See `LICENSE` and `NOTICE`.
