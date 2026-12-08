# #2453 — pack option relations (W147/W152) read only literal option words

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on the same fresh binary as notes/2427.

## Reproduction (`--dialect tcl8.6`, 1-based)

- `i2453_literal.tcl`: 2:1 W152, 2:17 W147, 2:17 W152.
- `i2453_proven.tcl` (issue witness), `i2453_proven_set.tcl`: nothing — reproduces as filed.
- But with the callbacks defined in the module the proven `$o` gives the literal findings:
  `i2453_defined_cb.tcl` / `_range` 5:1 W152, 5:17 W147, 5:17 W152; nested `i2453_defined_nested.tcl` 5:8/5:24;
  in a procedure `i2453_defined_proc.tcl` 6:5/6:21.
- tcllib 2.0 on tclsh 8.5.19–9.1.0 (`i2453_runtime.tcl`): `1 {The options -command and -TYPEcommand exclude each other}`
  for both literal and proven forms.

## Cause (not the one filed)

The witness's `-command handle` is a deferred callback naming an undefined `handle`; the deferred-writes scan cannot
read it, so `DeferredWrites::any` makes every variable externally mutable flow-insensitively (sccp.rs
`writes_any_variable`, `escaping_names`), and `o#1` is overdefined at its own definition. A/B: `i2453_only_handle.tcl`
(defined) → const, findings fire; `i2453_only_rec.tcl` (undefined) → overdefined, nothing. Not pack-specific:
`i2453_after_unknown_glob.tcl` (`after 100 handle` + `glob -directory root $o …`) loses W147 too.

## Status

The option-relation re-run (`proven.rs` → `proven_option_relations`) works. The limit is that an unreadable deferred
callback's writes apply at every point, although Tcl runs a deferred callback only where the event loop is serviced.
That is a `DeferredWrites` / SCCP trace-input design change shared with the W210 group (existence rung) and
group 7 (liveness, propagation); to be re-scoped with the maintainer rather than patched in the option path.
Side finding: W304 in `i2453_after_unknown_glob.tcl` 3:22 says `$o` "currently resolves to '-path'" while the
lattice holds it unknown (`classify_w304` uses a textual last-literal-set).
