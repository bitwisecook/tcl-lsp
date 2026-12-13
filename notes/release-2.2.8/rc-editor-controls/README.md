# Reference controls for the RC editor checks

The reference runs cover the original snippets and reconstructed controls for #2265, #2287, #2497, #2507, #2573, #2574, #2728 and #2166. The checks still need the fresh RC build. [External-report inventory](../rc-external-inventory.md)

- #2265's exact expression and direct `string length` control exit 0 with empty stdout and stderr on all five Tcl releases. The exact snippet includes the full semantic-token spans for `length` at 0:19 and `abcdef` at 0:26.
- #2287's report-date and follow-up files each have 44 `-body` and `-result` tokens. Check their decorator spans before and after moving the import. Across all five Tcl releases, forgetting the import leaves `test` unresolved, and importing over the local procedure reports `already exists`. In the source-order control, Tcl reports the first `test` missing and executes the second. Only the latter's two option tokens should be decorators. [15 Tcl results](2287-reference.json)
- #2497's original declarations load on Tcl 8.6, 9.0 and 9.1. The invocation control prints `reached`. The unrelated class contributes its own method and reference. The original source includes the method definition at 14:11 and its `my` call at 4:11.
- #2507's three hexadecimal expressions keep the `scan` advice at CLI 1:13, 2:13 and 3:13 and LSP 0:12, 1:12 and 2:12. Check W100 on both surfaces, O111 in LSP, and the empty code-action list at each position. The arithmetic control still offers a brace edit. The original expression and the `scan` form both print `255 17 118 6` on Tcl 8.4–9.1, and the arithmetic control prints `6`. [15 Tcl results](2507-reference.json)
- #2573's quoted `foreach` needs the three class definitions at runtime. The control supplies them, defines `m` at one written site and calls it once. It prints `reached` on Tcl 8.6, 9.0 and 9.1. The original `myMethod` has one lens with zero references in the editor.
- #2574's global `callback` keeps W002 and the helper-namespace explanation on the Tcl 8.6 profile. The method with the shim works on Tcl 8.6–9.1. Without the shim, the method raises on Tcl 8.6 and works on 9.0 and 9.1. Both surfaces report W002 and W123 at the unshimmed 8.6 call. The known global Tcl 9.0 diagnostic gap remains recorded under C219. [25 Tcl results](2574-reference.json) [C219 triage](../recheck-observations/README.md#c219-an-unreachable-tcloo-shim-masks-w123)
- #2728's original `globalOptions` method has a definition at 7:11 and the reference inside `llength` at 15:21. The combined control calls `globalOptions` four times and `other` twice. It prints `reached` on Tcl 8.6, 9.0 and 9.1. The `nosuch` control raises an unknown-method error and has W308. [50 Tcl results](tcl-reference.json)
- #2166's exact two-word procedure with a statics list loads in Jim 0.76–0.84 and Tcl 8.4–9.1 rejects its arity. The Jim statics control prints 1 and then 2 on all nine Jim releases. Verify the explicit `tcl-jim` language ID and the `jimsh` shebang, and keep the plain Tcl arity diagnostic. [23 interpreter results](jim-reference.json)

For each source, open it in a separate workspace and probe the same fresh product build. Set `release` to the Tcl release line. For Jim use `--dialect jim` and `--language-id tcl-jim`. For the shebang control use `--dialect auto` and `--language-id tcl`.

```sh
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
python3 "$probe" lsp code-lens "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --strict --require-fresh --json
python3 "$probe" lsp references "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --at "$method" --require-fresh --json
python3 "$probe" lsp code-action "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --at "$expression" --require-fresh --json
python3 .claude/skills/lsp-client/lsp_client.py --server-dir "$(dirname "$repro")" \
  --server-bin "$bin/tcl-lsp-server" semantic-tokens "$repro"
"tclsh$release" "$repro"
```
