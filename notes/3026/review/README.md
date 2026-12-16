# Array element alias review

The [first PR review](https://github.com/bitwisecook/tcl-lsp/pull/3068#discussion_r4951988498) identified a missing physical entry in the standalone runtime when an `upvar` points to an undefined array element. The extended lifecycle control at `38f27d1f4` reproduces it on both a procedure-local array and a namespace array. It also exposes TclVM retaining the physical entry after the last alias dies. Native Tcl invalidates searches immediately on insertion, counts the undefined physical entry while either alias lives, and removes it when the last alias goes away. A new alias to the collected key invalidates the next search again.

The first PR head `79723bea8` produced these differences against pinned Tcl 8.6.18. [Standalone](standalone-red.diff) · [TclVM](tclvm-red.diff)
