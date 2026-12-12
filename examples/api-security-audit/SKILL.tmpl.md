# API Security Audit ({{ params.framework }})

Audit all **{{ params.framework }}** route handlers for findings at or above
**{{ params.severity }}** severity.

{% if ctx.model.reasoning_tier == "fast" or ctx.model.reasoning_tier == "standard" %}
Follow this exact sequence per file:
1. Locate route definitions and middleware chains.
2. Verify authentication guards before checking request schemas.
3. Record file path, line number, and a concrete exploit path.
{% elif ctx.model.reasoning_tier == "unknown" %}
Work methodically: authentication, then authorization, then input validation.
{% endif %}

{% if params.include_fixes %}
Include a minimal patched code snippet for each finding.
{% endif %}

{% include "owasp" %}

When formatting machine-readable output, load the `sarif` sub-skill.
