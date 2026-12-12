Apply the OWASP API Security Top 10 checklist at **{{ params.strictness }}** strictness.

{% if params.strictness == "high" %}
Flag every finding, including informational ones, and require a proof of concept for each.
{% else %}
Report only actionable findings with a clear attack path.
{% endif %}
