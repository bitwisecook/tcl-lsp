# Tcl's locales for `clock`

`locales.txt` holds the message catalogues that C Tcl 9.0.5 uses for
`clock -locale`: those of `library/msgs/*.msg`, and the root's and the calendar
change dates from `library/clock.tcl`. `tcl_cmd_core::clock` compiles it in.
Each section starts with a `[locale]` line, the root's is `[]`, and has one
`KEY value` line for each message. The source files are Tcl scripts, so this is
their content in another form.

Tcl 9.1.0 has the same content, but fails to read its Hebrew file. `EARLIER` in `../../src/clock/catalog.rs` has
the few messages that differ in 8.5 and 8.6.

## Updating

Run this with the `tclsh` of the pinned release:

```bash
tclsh9.0 scripts/codegen/clock-locales.tcl \
    rust/tcl-cmd-core/vendor/tcl_clock/locales.txt
```

## Licence

Tcl is distributed under the BSD-style Tcl licence; see
[`license.terms`](license.terms). The messages are copyright their original
authors (the Tcl Core Team and contributors).
