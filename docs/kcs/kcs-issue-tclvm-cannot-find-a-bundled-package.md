# KCS: tclvm cannot find msgcat or another library package

> **Audience:** User
> **Type:** Issue

## Applies to

tcl-lsp-cli

## Question

Why does `package require msgcat` work in `tclsh` but fail in `tclvm`?

## Symptoms

- `package require msgcat 1.6` fails with `can't find package msgcat 1.6`.
- `[info library]` fails with `no library has been specified for Tcl`.
- `$auto_path` is empty.
- Or `tclvm` prints `tclvm: TCL_LIBRARY is Tcl 9.0.4's library; Tcl 8.6.18
  uses its own` before your script runs.

## Answer

`tclvm` carries the Tcl script library of each release it runs. At startup it
uses the one `TCL_LIBRARY` names when that library belongs to the release you
picked with `--tcl-version`. Otherwise it uses its own copy of that release's
library, and writes it once to your cache folder (`$XDG_CACHE_HOME/tcl-lsp/tcl-library`,
or `~/.cache/tcl-lsp/tcl-library`).

1. Check that `tclvm` can write to your cache folder. With no writable cache
   folder, and no `TCL_LIBRARY`, it runs with no library.
2. If you point `TCL_LIBRARY` at a library of your own, pick the `tclvm`
   release that matches it:

   ```bash
   TCL_LIBRARY=/path/to/tcl9.1.0/library tclvm --tcl-version 9.1 script.tcl
   ```

3. Run `puts $auto_path`. It now lists the library and its parent folder.

The `tclvm: TCL_LIBRARY is Tcl <release>'s library` line means `TCL_LIBRARY`
names another release's library, so `tclvm` used its own. Unset `TCL_LIBRARY`, or change
`--tcl-version` to match it, to stop the message.

## Related

- [How do I manage Tcl packages?](kcs-howto-manage-tcl-packages.md)
- [KCS index](README.md)
- [Glossary](../GLOSSARY.md)
