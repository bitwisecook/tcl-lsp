# C79 and C83 draft patches

C79: apply `test-first.patch`, then `implementation.patch`. C83 equivalent-version identity tests are staged separately in `c83-test-first.patch`, intended after the C79 implementation. Drafts are off-tree; no Cargo command was run and no production implementation was tested.

Oracle receipts for C79 are in `/tmp/tcl-since-225/2189/review/c79-cases.tcl` and its `c79-cases-C*.stdout/.stderr`: pinned Tcl 8.4–9.1 agree on registration order for distinct versions, replacement preserving the position, provided-only exclusion, forget, and re-registration. Loader controls remain independent: unconstrained selects 2.0; default stable minimum `1` and exact `1.0` select 1.0.

C83 receipt files `tie-control-corrected.tcl` and `tie-corrected-C{8.4,8.5,8.6,9.0,9.1}.stdout/.stderr` exercise equivalent spellings in both registration orders. C retains one inventory row using the first spelling, but replaces its script with the latest registration. Both `package ifneeded tie 1.0` and `package ifneeded tie 1.0.0` return that replacement. Requiring the package runs the replacement and returns the spelling that script provides. Example stdout:

```
forward 1.0 {set ::picked second:1.0.0; package provide tie 1.0.0} {set ::picked second:1.0.0; package provide tie 1.0.0} 1.0.0 second:1.0.0
reverse 1.0.0 {set ::picked second:1.0; package provide tie 1.0} {set ::picked second:1.0; package provide tie 1.0} 1.0 second:1.0
```

Pinned source `/workspace/tcl-lsp/tmp/tcl9.0.4/generic/tclPkg.c:1181-1205` scans existing entries with `CompareVersions`; equal versions replace the existing script and keep its version field. It only creates and inserts an availability record when no equivalent version was found (`1213-1224`). `package versions` emits the retained records (`1495+`). The old draft's claim that C selects a last-registered equivalent candidate was wrong: it conflated the replacement script with the retained version spelling and exact query spelling.

C79 implementation choice: retain the existing exact-spelling maps and add one `u64` registration ordinal to each value (+8 bytes/value, +8 bytes per package state), versus duplicating every version string in a registration vector. Registration remains HashMap O(1) / BTreeMap O(log N); enumeration sorts borrowed key references by ordinal, O(N log N) with O(N) small tuple scratch and no temporary key string clones. Candidate collection stays separate from display order.

C83 needs comparator-equivalent identity in addition to C79 order. Proposed shared owner: add a `tcl-dialect` `PackageVersionKey` produced from validated `ParsedVersion::parse_for(version, release)`, stripping Tcl 9 `+` metadata for equality and trimming only trailing zero components under CompareVersions semantics. Encode disjoint numeric / alpha / beta segments using already-leading-zero-trimmed numeric runs; retain the original registered version spelling in the value. Derive Hash and Ord so native HashMap and standalone BTreeMap can look up an equivalent spelling in expected O(1) / O(log N), update the existing script and ordinal without moving the key, and return the first spelling for display. This is a design proposal only; the C83 patch stages tests, not the shared key implementation. It needs fixed-input tests for trailing zeros, leading zero runs, Tcl 9 suffix equality, and alpha/beta components before implementation.
