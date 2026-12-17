# Whole-array writes and ordered element reads

Fresh CLI on `972f70da` warns on the restored element even though the Tcltest case returns 2. The before-write and different-array fixtures report the genuine missing element. All fifteen pinned Tcl cases pass across 8.4.20 through 9.1.0. [Review](https://github.com/bitwisecook/tcl-lsp/pull/3066#discussion_r4960169722) · [Fresh red diagnostics](red-972f70da.json)
