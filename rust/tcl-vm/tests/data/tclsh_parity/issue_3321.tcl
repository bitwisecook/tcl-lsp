# #3321: Tcl 8.4: both runtimes quote `#a` as a list element where Tcl 8.4 does not
lappend l #a
puts $l
