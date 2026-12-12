# C221 a sourced file can rebind a later typed store

The [rebound fixture](repros/rebound/main.tcl) sources a library that replaces `::set` with a procedure that prints every assigned value. The original prints `1`, `2`, `2` on separate lines. Full `tcl opt` on a clean build of `rust` `f593e57d4` removes the first `set s 1` through O126. The C199 candidate at `674d6ac39` produced the same comparison and diagnostics for both fixtures. The rewrite prints `2`, `2`. The [ordinary-library control](repros/control/main.tcl) prints `2` both ways. This holds on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Each run exits 0 with empty stderr and completes with Tcl code 0 and an empty result.

Fresh CLI and settled LSP report W220, `Assignment to 's' is never read`, on the first store in both programs. It is at CLI 2:16 and LSP 1:15 on all five profiles.

Deferred pending a command-table entry proof for separately sourced code. The ordinary library and the replacement reach the same source-level call in `main.tcl`. The existing store-observer controls require safe rewrites of the ordinary stores. The C199 check handles named rebinding in the analysed module. [C199 controls](../c199/README.md)

Build from a rust worktree, set `fixture` to an absolute path to one of the two fixture directories, and repeat for `release` values `8.4`, `8.5`, `8.6`, `9.0` and `9.1`.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
replay=$(mktemp -d)
cp "$fixture/main.tcl" "$fixture/lib.tcl" "$replay/"
python3 "$probe" diag "$replay/main.tcl" --tcl-bin "$bin/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$replay/main.tcl" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$bin/tcl" opt --profile full --dialect "tcl$release" "$replay/main.tcl" > "$replay/rewrite.tcl"
(
  cd "$replay"
  printf 'puts [list [catch {source main.tcl} result] $result]\n' > result.tcl
  "tclsh$release" main.tcl
  "tclsh$release" result.tcl
  cp rewrite.tcl main.tcl
  "tclsh$release" main.tcl
  "tclsh$release" result.tcl
)
```
