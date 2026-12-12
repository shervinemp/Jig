{% if ctx.model.reasoning_tier == "high" %}
High path.
{% elif ctx.model.reasoning_tier == "unknown" %}
Conservative path.
{% endif %}
