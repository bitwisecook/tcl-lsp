# W140 and variable fragments in a protected word

The [exact script](exact.tcl) reads an unset scalar inside a quoted word before the deletion substitution. The catch returns after the failed read and Tcl prints `1` on all five pinned releases. The archived fresh products from `07e29ffe5` instead report W140 at CLI 1:100 and settled LSP 0:99. The missing array element and dynamically named command controls also report a false W140 on every profile. [Review finding](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4903379370) [Fresh PR-head results](pr-head.tsv) [45 Tcl reference results](tcl-results.json)

The bare-variable and nested catch cases stay quiet. Moving the deletion first, escaping the dollar sign, writing it as braced data and running the script outside a protected body with the scalar set all leave the child missing. The product warns for each of those four controls on all profiles.

Replay the fixture from this directory with each pinned Tcl. Probe diagnostics from the issue worktree with fresh products.

```sh
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
cargo test --locked -p tcl-compiler --lib w140_tracks_protected_word_fragments_in_order_2911
```

The new compiler regression failed on the exact report with W140 at the final eval. The candidate uses the source spans from the retained word fragments to account for the read at its position. A read that follows a command substitution cannot stop that earlier command. All 340 saved Tcl reference executions across the #2911 fixtures replayed with identical results. Candidate verification is running.
