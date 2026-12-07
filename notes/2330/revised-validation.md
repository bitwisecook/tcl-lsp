# Revised #2330 validation

The test-first patch exercises the standalone `source` builtin and adjusts the VM capability integration tests. Earlier VM assertions encoded the replacement-character fallback and combined Tcl 9 options that C Tcl rejects. The fix-only patch shares the source option parser with the command registry and the file decoder with the channel encoding owner. Ordinary UTF-8 and unchanged ASCII borrow the read buffer. Conversion runs before script evaluation, so a failed decode leaves existing evaluation and script-stack state alone.

The pinned C Tcl option/default/error-precedence captures are in the parent directory. Run `probe-safe.tcl` from the local `oracle` directory with each pinned Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0. Set `TCL_LIBRARY` to that tree’s `library`. The corresponding `*.safe.out` captures complete on all five versions. They show byte-preserving malformed UTF-8/ASCII under Tcl 8, POSIX EILSEQ under Tcl 9, release-specific supplementary decoding, and BOM/newline/EOF normalization. The `*.mode.out` captures add UTF-16 EOF at a code-unit boundary, binary/empty encoding and UTF-16 BOM. The pinned 8.4 native executable crashes in the exploratory malformed UTF-16 series, so that partial log does not define the 8.4 Unicode policy.

Remaining boundaries observed in review:

- Tcl 8.6 accepts an isolated UTF-16 surrogate in the source script, remaining lossless in the shared byte decoder. The VM's compiler ingress accepts a Rust string and projects a surrogate to U+FFFD. Accepting lossless Tcl text there requires a compiler-ingress change.
- Existing host read failures keep their reason and priority over a named-encoding error. The native source handlers do not currently attach the C Tcl POSIX ENOENT error code for a missing file.
- The implemented codec vocabulary remains the shared built-in set. C Tcl can also load additional encoding tables.

Patch application and edition-specific formatting checked without Cargo. Test both product runtimes and run the tcl-cmd-core and tcl-registry suites after the gate handover. Run the existing smoke and drift gates before pushing.

## Additional source decoder controls

Pinned C Tcl 8.6 preserves an isolated UTF-16 surrogate as bytes `ed a0 80`.
C Tcl 9.0 raises `POSIX EILSEQ` before evaluating that script. Both releases
ignore malformed UTF-16 after the channel’s control-Z marker. Both retain the
supplementary character U+1D11E from valid UTF-8. Tcl 8.4 and 8.5 read those
four UTF-8 bytes as four characters. The first is U+00F0. The direct shared
owner tests and the expanded product replay are staged. The VM compiler’s
handling of an isolated surrogate is tracked with #2177.
