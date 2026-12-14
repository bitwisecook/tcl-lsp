# #2999 binary format controls

The [scalar field control](binary-scalar-field.tcl) saves one spelling per command shape. Tcl 8.4.20 through 9.1.0 reject multi-element, empty and braced-list spellings for an uncounted double field and pack two numbers when a count is supplied. TclVM from the fresh integrated build `80c698726` on the 9.0 profile accepts the first and third cases, and reports a list-count error for the empty case. The shared packer splits a scalar field through the list reader before the double read. [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/2999#issuecomment-7698599369)

Run `tclsh9.0 binary-scalar-field.tcl` and `tclvm --tcl-version 9.0 binary-scalar-field.tcl`, then repeat with 8.4, 8.5, 8.6 and 9.1. The float packing boundary controls are in [the C156 fixture](../2933/repros/c156-float-pack.tcl).
