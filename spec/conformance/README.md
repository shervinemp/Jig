# Conformance Suite

An implementation conforms (SPEC.md Section 1) only if it reproduces every fixture's
expected result. A fixture is a directory:

```
conformance/<case-id>/
  case.yaml            # invocation + expectation
  ctx.json             # optional static ctx payload (default {"ctxVersion": "1.0"})
  input/
    workspace/         # repo-like tree: skill dirs, optional skillbuild.lock.json
  expected/
    output.md          # expect: ok    - exact bytes (UTF-8, LF, one trailing newline)
    error.json         # expect: error - {"code": "...", "path": "..."} (path optional)
```

`case.yaml`:

```yaml
skill: root        # directory name under input/workspace
params: {}         # optional params object
expect: ok         # ok | error
```

Rules:

- Expected files are compared with CRLF normalized to LF, so fixtures pass on any
  checkout.
- Error fixtures compare the error `code` and, when present, the `path`; messages are
  implementation-specific and are not compared.
- No fixture may depend on network access. Git sources are represented as local
  directories referenced with `path:`; the `git:` grammar is covered by
  reference-parsing fixtures only.
- Fixtures never contain real secrets.

Covered today (7 fixtures): typed params flowing into an inline import with trust
verified from the lockfile (`params-and-inline`), lazy import references
(`lazy-import`), ctx `unknown` branch handling (`ctx-unknown-branch`), verbatim
blocks plus `join`/`lower` filters (`verbatim-and-filters`), and the error paths
`E_PARAM_INVALID`, `E_IMPORT_CYCLE`, `E_TOOL_ESCALATION`.

Still wanted: every operator and whitespace case from SPEC.md Section 7, one fixture
per error code in Section 14, ctx negotiation cases, digest vectors, and a
repeated-compile determinism assertion.
