# #2853 merge-train blocker: exact-once counts

Review: https://github.com/bitwisecook/tcl-lsp/pull/2853#issuecomment-7547700316

`run.sh` (main checkout, detached at 06c3740b) builds debug `tcl` and `tcl-lsp-server`, runs the four
extension-test producers into `results/`, then:

| step | result |
|---|---|
| partitions 1/3, 2/3, 3/3, multi-folder | exit 0 (`ext-*.log`) |
| `verify-vscode-test-results.mjs` on head | exit 1, `single-root aggregate expected outcome counts drifted` (`verify-before.txt`) |
| `test-vscode-test-partitions.sh` on head | exit 0 (`partitions-before.txt`) |
| `verify-vscode-test-results.mjs` with `fix.patch` | exit 0, 980 identities / 979 passed / 1 pending single-root, 14/14 multi-folder (`verify-after.txt`) |
| `test-vscode-test-partitions.sh` with `fix.patch` | exit 0 (`partitions-after.txt`) |
| `commands.test.js` moved to partition 2 | `verify-vscode-test-partitions.mjs` exit 1, `commands.test.js must run in partition 3, ...` (`rebalance.txt`) |

`fix.patch` is commit 67420030 on claude/group13-2593.
