# #3285 on a clean build of `69c12becb`

PR #3285 words `array` errors as each Tcl release does. `target/` was removed
first; `products.sha256` names the binaries.

| Fixture | Rows |
|---|---|
| `messages` (new `array_messages.tcl`), both runtimes | 10/10 |
| `array`, `c241-array-arity`, `c241-dict`, `linked-cells`, both runtimes | 10/10 each |
| `locals`, TclVM | 10/10 |
| `storage`, `element-alias-indexed-write`, TclVM, 9.0 and 9.1 | 4/4 each |

A row is one runtime's whole output against one pinned release (8.4.20, 8.5.19,
8.6.18, 9.0.5, 9.1.0). `array default` storage in the standalone runtime (C184)
stays open on #2545.
