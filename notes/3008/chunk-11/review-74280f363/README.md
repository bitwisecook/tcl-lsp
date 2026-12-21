# #3216 exact review on 74280f363

The two P2 reports reproduce with fresh products on the published head and the pinned Tcl 8.6.18, 9.0.5 and 9.1.0 shells. [Method finding](https://github.com/bitwisecook/tcl-lsp/pull/3216#discussion_r5008971493) · [Tailcall finding](https://github.com/bitwisecook/tcl-lsp/pull/3216#discussion_r5008971511) · [Initial observations](native-and-product.txt)

Tcl 8.6 uses the position of original word 3 for a method definition. Block and inline forms therefore select different words. Local `e176410f2` uses the existing literal word reader to select that position and keeps the Tcl 9 body location rule. Its regression covers a dynamic block body, a dynamic inline name, and distinct method-name and body lines. The focused CLI test passes. [Method correction](method-location.diff) · [Test result](method-test.txt)

For direct and dynamically dispatched tailcalls, Tcl reports the caller's active command. The published TclVM reports either the retired issuer or a synthetic empty command frame. The pinned reproduction also covers a nested caller, an alias and a coroutine. Q11.19 covers the command-frame-only correction around the existing tailcall teardown and scheduling. [Tailcall witness](tailcall-callers.tcl) · [Native and product outputs](tailcall-callers-red.txt)

The method correction passes all 50 TclVM CLI fixture tests. Its separate file and stdin replay matches all 16 rows on the eight C Tcl builds. The tailcall CLI regression fails on the retired issuer and synthetic-frame outputs before the production correction. [CLI suite](method-all-tests.txt) · [Method replay](method-e176410f2.json) · [Tailcall fail-first result](tailcall-test-red.txt) · [Tailcall regression](tailcall-test.diff)

The method correction uses a copyable word-position index at `84b0e7bc1`. Focused TclVM and CLI Clippy passed with warnings denied. [Clippy](focused-clippy.txt)

Tcl 8.6 literal locations after a nonempty expanded definition prefix are covered in the corrected CLI test. Empty dynamic expansion is a separate C106 argv-transport case. For a multiline inline definition with an empty prefix, native Tcl 8.6 uses the definition command line and the corrected TclVM reports the method-name line. For Tcl 9 the original and corrected TclVM omit some file-entry locations that native Tcl reports in the same witness. The broad expansion transport cases stay on #3008. [Empty-expansion witness](tcloo-empty-expansion.tcl) · [Native and product outputs](tcloo-empty-expansion.txt)
