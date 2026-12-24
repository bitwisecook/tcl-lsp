### t1
puts [eval {set x 5
if {0} {puts no}}]
### t2
set f [open tcl-lsp-top.tcl w]; puts $f "set x 5\nif {0} {puts no}"; close $f
puts "<[source tcl-lsp-top.tcl]>"; file delete tcl-lsp-top.tcl
