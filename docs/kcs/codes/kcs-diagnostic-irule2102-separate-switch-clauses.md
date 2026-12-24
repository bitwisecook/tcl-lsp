# KCS: IRULE2102 — Separate iRules switch pattern and body arguments

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, command-walk

## Profiles

F5 iRules, opt-in

## Why

In the separate-argument form, Tcl substitutes each pattern word before
`switch` runs. Put literal patterns and their scripts in one braced clause
list to keep the patterns literal. Keep the separate-argument form when
you intentionally compute patterns before the call.

## Example

```tcl
switch -- $path /ready { return } /alive { return }
```

A braced clause list preserves the behavior of this example.

```tcl
switch -- $path {
    /ready { return }
    /alive { return }
}
```

Enable this check in editor settings or with `tcl diag --enable IRULE2102`.

## Related

- [KCS codes index](README.md)
- [W106 — Unbraced switch body](kcs-diagnostic-w106-unbraced-switch-body.md)
