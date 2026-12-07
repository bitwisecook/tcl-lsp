# C79 focused adapter tests on origin/rust

`tests.patch` adds one fixed-input product-surface test to each current adapter test module, based on `origin/rust` (`6a03f4e57`). The patch is tests-only; it applies cleanly with `patch -p1 --dry-run` against that source copy. No Cargo command was run.

Oracle receipts: pinned `c79-cases-C8.4/8.5/8.6/9.0/9.1.stdout` report `package-4.13` as `{second script} {1.4 1.2 3.1}`. The broader pinned oracle files `c79-C8.4/8.5/8.6/9.0/9.1.stdout` also exercise same-spelling replacement; e.g. Tcl9 emits `replace {4.4 4.13 4.45} replacement`. Both are ordinary Tcl 8.4–9.1 oracle outcomes.

The tests register exact, distinct spellings `1.4`, `1.2`, `3.1`, assert the returned order, replace only `1.2`'s script and assert its slot remains, confirm `package ifneeded ... 1.2` returns the replacement, and confirm a provide-only version is absent from `package versions`. The standalone runtime already omits provided-only versions; the common assertion records parity and catches the native adapter's extra-entry behavior.

Stale `/tmp/tcl-since-225/2189/c79/implementation.patch` applies to these current sources on a dry run, but it is a separate C79-era implementation draft, not part of this test patch. It changes exact-spelling map values and display enumeration. It has no C83 canonical-key integration, so do not treat it as the implementation of equivalent-spelling registration. Preserve existing loader candidate APIs/iteration while staging the display-order fix; do not make `package versions` display ordering become loader-selection ordering.
