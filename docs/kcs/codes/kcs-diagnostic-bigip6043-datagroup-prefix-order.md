# KCS: BIGIP6043 — Order-sensitive data-group prefix search

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

## Profiles

BIG-IP 21.1.0.1 LTM with HTTP and TCP profiles

## Why

`class search -value` with `starts_with` looks for a configured key
that begins with the supplied item. When several eligible keys have
different data values, changing their order can change which value
the search returns.

## Example

Suppose `/Common/routes` has the following records.

```text
/probe/         short
/probe/detail/  long
```

```tcl
class search -value /Common/routes starts_with /probe/
```

Both records start with `/probe/`, so the result can be `short` or
`long` depending on record order. If the intended operation is to
find the longest configured key that prefixes the request item,
use `class match -value $item starts_with /Common/routes`.

The diagnostic checks literal prefix searches against internal
string records with distinct values in a known configuration.

## Related

- [KCS codes index](README.md)
- [F5 class command](https://clouddocs.f5.com/api/irules/class.html)
- [S6 appliance observations](../../design/f5/bigip-appliance-confirmation.md#s6--data-group-selection-and-ordering)
