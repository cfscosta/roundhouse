# Not `str`: Python spells these three `None`, `True` and `False`.

from __future__ import annotations


def ruby_to_s(value: object) -> str:
    if value is None:
        return ""
    if value is True:
        return "true"
    if value is False:
        return "false"
    return str(value)
