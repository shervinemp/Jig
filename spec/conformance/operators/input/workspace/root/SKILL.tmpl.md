{% if params.tier == "high" %}high{% elif params.tier == "unknown" %}unknown{% else %}other{% endif %}
{% if "security" in params.tags %}has-security{% endif %}
{% if params.name != "" and not (params.name == "admin") %}named{% endif %}
{% if params.tier in params.tags or params.name %}combo{% endif %}
