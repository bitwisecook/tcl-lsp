# #2330 source decoding: Tcl VM and standalone comparison

Origin under review: `8915f618ae894d329716ac43737bd78c2d749936`. Commands were run from the already-built `target/debug/tclvm` (`--tcl-version 8.6|9.0`), pinned `tclsh8.6`/`tclsh9.0`, and already-built standalone `target/debug/examples/run_script`. Each invocation's raw stdout, raw stderr, and exit status is captured as separate files named `actual-<runtime>-<version>-<fixture>.*` in this directory.

Fixture contents are actual bytes: `latin1.tcl` is `puts caf\xe9\n`; `utf8.tcl` is `puts caf\xc3\xa9\n`. Both are sourced with `-encoding iso8859-1` by `outer-<fixture>-as-iso.tcl`.

| Runtime/version | Latin-1 file | UTF-8 bytes interpreted as Latin-1 |
|---|---|---|
| `tclvm` 8.6 | status 0, stdout `café\n` (`636166c3a90a`) | status 0, stdout `cafÃ©\n` (`636166c383c2a90a`) |
| Tcl 8.6.18 | same | same |
| `tclvm` 9.0 | same | same |
| Tcl 9.0.4 | same | same |
| standalone `run_script` (9.0 default) | status 0, empty stdout | status 0, stdout `café\n` (`636166c3a90a`) |

Every capture above has empty stderr. These comparisons show the VM decoder is already correct for this explicit option. The standalone runtime ignores it: for valid UTF-8 bytes it leaves the text unchanged, and for the actual Latin-1 byte it produces no output while returning success. The Latin-1 witness is needed to distinguish “the option is ignored but this input happens to be valid UTF-8” from correct option handling.

Patch rebase recommendation: after `decode_source_text(&raw, path, version, system_encoding, encoding)` returns UTF-8-decoded/normalized script bytes, keep those as the `src` passed for evaluation, but continue calling `vm.eval_sourced_file(&path, src, &raw)`. `FileCompileInput.bytes` is explicitly the *raw original bytes* and feeds sourced-file artifact identity; `ScriptCompileTarget.source` is the decoded Tcl text. The revised patch's `vm.eval_file(...)` loses the former and should be replaced. The separate `src`/`raw` parameters preserve both identity and semantics without conflating them.
