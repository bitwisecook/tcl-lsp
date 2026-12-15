# Tcllib package identities in W120

[Issue #3039](https://github.com/bitwisecook/tcl-lsp/issues/3039) covers the diagnostic difference found while replaying the Tcllib corpus for #1956. `cat.tcl` requires `tcl::chan::core` and inherits its class. `httpd.tcl` requires `fileutil::magic::filetype` and invokes its command. The standalone diagnostic asks for the parent namespace even when the actual package is already required.

The [loaded fixture](actual-providers.tcl) covers four affected commands. On freshly built `d22d02f55` products the Tcl 8.6, 9.0 and 9.1 CLI profiles each report W120 at 5:42, 6:44, 7:44 and 8:14. The settled LSP reports no W120 on those three profiles. With the [requirements removed](missing-providers.tcl), both products report four warnings with the same incorrect package names. The CLI positions for that control are 1:42, 2:44, 3:44 and 4:14. The LSP positions are 0:41, 1:43, 2:43 and 3:13.

Run `python3 .claude/skills/tcl-probe/tcl_probe.py diag FILE --tcl-bin /path/to/tcl --require-fresh --show-suppressed --dialect tcl8.6 --dialect tcl9.0 --dialect tcl9.1`. For each profile run `python3 .claude/skills/tcl-probe/tcl_probe.py lsp diagnostics FILE --server-bin /path/to/tcl-lsp-server --language-id PROFILE --require-fresh --settle`.

With Tcllib 2.0 on `TCLLIBPATH`, Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each print `1` and exit 0 with empty stderr for the loaded fixture. The missing-requirements control exits 1 at the first superclass. The pinned Tcl 8.4 package scan fails on Tcllib's multi-version index syntax, and the pinned Tcl 8.5 build cannot load the external TclOO package. Run `TCLLIBPATH=/path/to/tcllib-2.0/modules tclsh9.0 actual-providers.tcl` from this directory.

The registry groups the commands by a parent namespace in `commands/tcllib/misc_ext.rs`. The missing provider identities are recorded in `model/tcllib.rs::UNBACKED_PACKAGE_NAMES`. Tcllib's `virtchannel_core/pkgIndex.tcl` declares the three individual providers, with Tcl 8.5 floors for the channel classes and Tcl 8.6 for the transform class. Its `fumagic/pkgIndex.tcl` declares `fileutil::magic::filetype` 2.0.2.
