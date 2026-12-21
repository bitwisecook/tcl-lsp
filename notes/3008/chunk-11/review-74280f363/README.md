# #3216 exact review on 74280f363

The two P2 reports reproduce with fresh products on the published head and the pinned Tcl 8.6.18, 9.0.5 and 9.1.0 shells. [Method finding](https://github.com/bitwisecook/tcl-lsp/pull/3216#discussion_r5008971493) · [Tailcall finding](https://github.com/bitwisecook/tcl-lsp/pull/3216#discussion_r5008971511) · [Initial observations](native-and-product.txt)

Tcl 8.6 uses the position of original word 3 for a method definition. Block and inline forms therefore select different words. Local `e176410f2` uses the existing literal word reader to select that position and keeps the Tcl 9 body location rule. Its regression covers a dynamic block body, a dynamic inline name, and distinct method-name and body lines. The focused CLI test passes. [Method correction](method-location.diff) · [Test result](method-test.txt)

For direct and dynamically dispatched tailcalls, Tcl reports the caller's active command. The published TclVM reports either the retired issuer or a synthetic empty command frame. The pinned reproduction also covers a nested caller, an alias and a coroutine. Q11.19 covers the command-frame-only correction around the existing tailcall teardown and scheduling. [Tailcall witness](tailcall-callers.tcl) · [Native and product outputs](tailcall-callers-red.txt)
