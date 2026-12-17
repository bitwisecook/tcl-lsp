# Whole-array writes and ordered element reads

Fresh CLI on `972f70da` warns on the restored element even though the Tcltest case returns 2. The before-write and different-array fixtures report the genuine missing element. All fifteen pinned Tcl cases pass across 8.4.20 through 9.1.0. [Review](https://github.com/bitwisecook/tcl-lsp/pull/3066#discussion_r4960169722) · [Fresh red diagnostics](red-972f70da.json)

The compiler regression fails at `9178d8eb`. The repair at `640fa86e` applies the existing place-write invalidation to the joined existence fact for a possible write. An array base write forgets the stale elements that belong to that base. A different array retains its separate facts. All 21 focused compiler tests passed. [Fail-first](fail-first-9178d8eb.log) · [Passing controls](passing-640fa86e.log)
