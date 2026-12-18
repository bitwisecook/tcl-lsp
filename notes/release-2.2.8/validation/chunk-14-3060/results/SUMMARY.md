## Totals per binary and dialect (CLI; error-severity diagnostic vs tclsh error)

| binary | dialect | AGREE_CLEAN | AGREE_ERR | FALSE_POS | MISS | total |
|---|---|---|---|---|---|---|
| fixed | tcl8.4 | 1 | 3 | 0 | 282 | 286 |
| fixed | tcl8.5 | 17 | 24 | 0 | 287 | 328 |
| fixed | tcl8.6 | 237 | 36 | 4 | 135 | 412 |
| fixed | tcl9.0 | 238 | 36 | 4 | 134 | 412 |
| fixed | tcl9.1 | 172 | 28 | 4 | 124 | 328 |
| base | tcl8.4 | 1 | 3 | 0 | 282 | 286 |
| base | tcl8.5 | 16 | 82 | 1 | 229 | 328 |
| base | tcl8.6 | 184 | 68 | 57 | 103 | 412 |
| base | tcl9.0 | 184 | 67 | 58 | 103 | 412 |
| base | tcl9.1 | 125 | 57 | 51 | 95 | 328 |

## Per category, tcl9.0 (fixed / base)

| category | n | AGREE_CLEAN | AGREE_ERR | FALSE_POS | MISS |
|---|---|---|---|---|---|
| chan-create | 10 | 5 / 5 | 1 / 1 | 0 / 0 | 4 / 4 |
| create-new | 27 | 27 / 3 | 0 / 0 | 0 / 24 | 0 / 0 |
| create-new-dup | 6 | 0 / 0 | 0 / 6 | 0 / 0 | 6 / 0 |
| create-new-err | 6 | 0 / 3 | 3 / 0 | 3 / 0 | 0 / 3 |
| create-new-extra | 12 | 8 / 0 | 0 / 4 | 0 / 8 | 4 / 0 |
| create-new-ns | 3 | 2 / 0 | 0 / 0 | 0 / 2 | 1 / 1 |
| edge | 34 | 28 / 23 | 1 / 2 | 0 / 5 | 5 / 4 |
| inst-core | 19 | 3 / 3 | 0 / 1 | 0 / 0 | 16 / 15 |
| inst-events | 30 | 14 / 13 | 0 / 2 | 0 / 1 | 16 / 14 |
| inst-xform | 16 | 2 / 2 | 0 / 0 | 0 / 0 | 14 / 14 |
| introspect | 24 | 24 / 21 | 0 / 0 | 0 / 3 | 0 / 0 |
| mixin | 12 | 11 / 11 | 0 / 0 | 0 / 0 | 1 / 1 |
| no-require | 6 | 0 / 0 | 0 / 0 | 0 / 0 | 6 / 6 |
| oo-define | 12 | 9 / 9 | 0 / 3 | 0 / 0 | 3 / 0 |
| pkg-require | 29 | 15 / 1 | 0 / 1 | 0 / 14 | 14 / 13 |
| plain-cmd | 6 | 6 / 6 | 0 / 0 | 0 / 0 | 0 / 0 |
| plain-cmd-err | 39 | 3 / 3 | 6 / 21 | 0 / 0 | 30 / 15 |
| regression-nearby | 61 | 41 / 41 | 13 / 14 | 1 / 1 | 6 / 5 |
| subclass | 54 | 40 / 40 | 9 / 9 | 0 / 0 | 5 / 5 |
| subclass-err | 6 | 0 / 0 | 3 / 3 | 0 / 0 | 3 / 3 |

## Changes base -> fixed (fixture x dialect rows whose diagnostics differ)

| dialect | improvement | regression | neutral |
|---|---|---|---|
| tcl8.4 | 0 | 0 | 0 |
| tcl8.5 | 5 | 62 | 5 |
| tcl8.6 | 59 | 38 | 13 |
| tcl9.0 | 60 | 37 | 13 |
| tcl9.1 | 53 | 35 | 9 |
| jim | 0 | 0 | 0 |

Regression rows by reason (tcl9.0):

- 12 x base E003 was accidental (tclsh error is runtime state / version); neither binary models it
- 12 x NEW MISS: wrong class subcommand lost its (accidental) E003; allow_unknown_subcommands=true
- 4 x NEW MISS: events ctor takes no args in Tcllib 2.0, registry says ?arg ...?
- 3 x E002 inside catch: generic analyser behaviour (same for `catch {string length}`), tclsh error is caught
- 3 x NEW MISS: `oo::define <registry class> method extra ...` then `$o extra 1 2` was E003 (true) on base, silent on fixed
- 3 x base E003 was on the create call itself (the false positive); fixed has no check on the instance call (allow_unknown_methods=true)
