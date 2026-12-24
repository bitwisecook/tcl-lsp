# KCS: BIGIP6045 — Exact search enumerates a data group

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

`lsearch -exact [class names /Common/routes] $path` constructs a list of
all record names before searching it. The configuration diagnostic marks
the `class names` call when it resolves to one nonempty internal string
data group.

Check whether the rule uses the matching index or only checks whether an
item exists. A direct `class match` call can answer membership questions
with the comparison mode selected for the data group.
[F5 class command](https://clouddocs.f5.com/api/irules/class.html)
