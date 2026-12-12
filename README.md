# Skills v2

Design and reference material for a deterministic, composable superset of the
[agentskills.io](https://agentskills.io) skill format.

> **Naming note:** "Skills v2" is a working name for an independent, draft superset
> profile of the agentskills.io format. It is not an official version of the Agent
> Skills standard and is not endorsed by its maintainers. "v1" in these documents
> refers to the published agentskills.io format; "v2" refers to this profile.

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

CLI (binary name `skills`):

```
skills lock   examples                                   # write examples/skills.lock.json
skills lock   examples --check                           # fail if the lockfile is stale
skills build  examples --skill owasp-api                  # compile one skill to examples/dist
skills build  examples --skill api-security-audit --params framework=fastapi
skills build  examples --skill api-security-audit --params framework=fastapi --check
skills lint   examples
skills verify examples                                  # signatures + directory digests
skills ci     examples --skill owasp-api                 # lock --check + verify + build --check
skills wrap   examples/api-security-audit --import owasp --rename strictness=severity
skills serve  examples                                   # MCP stdio server (search_skills, load_skill)
```

Options: `--check`, `--params key=value` (repeatable), `--skill name`, `--ctx file.json`.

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

