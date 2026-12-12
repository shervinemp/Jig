# Skills v2

Design and reference material for a deterministic, composable superset of the
[agentskills.io](https://agentskills.io) skill format.

## Contents

- `CRITIQUE.md` - audit of the original "Designing Skills v2" proposal and its 2.0-rc1
  spec, with severity ratings and remedies.
- `spec/v2.1-draft.md` - corrected normative sections: versioning, canonical
  determinism, trust model, import grammar, resolution/lockfile, directory digests,
  build workflow, params profile, contradiction lint, and the Meta-MCP tool surface.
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

CLI (binary name `skills`):

```
skills lock   examples                                   # write examples/skills.lock.json
skills lock   examples --check                           # fail if the lockfile is stale
skills build  examples --skill owasp-api                  # compile one skill to examples/dist
skills build  examples --skill api-security-audit --params framework=fastapi
skills build  examples --skill api-security-audit --params framework=fastapi --check
skills lint   examples
skills serve  examples                                   # MCP stdio server (search_skills, load_skill)
```

Options: `--check`, `--params key=value` (repeatable), `--skill name`, `--ctx file.json`.

Implemented: manifest loading, params defaults/validation, ctx defaults and
negotiation, `path:` imports (inline/lazy, DAG cycle and depth checks, trust
verification against the lockfile, inline downgrade for unverified imports with
quarantine placeholders, tool-permission monotonicity), the restricted template engine,
canonical output, provenance, the canonical directory digest, and a 2-tool MCP stdio
server (`serve`).

Known limits of the reference implementation: `git:` references parse per the spec but
resolution is out of scope (path imports only); `pattern` matching and signature
verification are left to hosts; the MCP server uses default ctx (no `_meta` session ctx
yet); contradiction lint currently covers unused imports and ctx-`unknown` fallthrough
only.

## Status

Design phase with a working reference compiler covering the deterministic core.
