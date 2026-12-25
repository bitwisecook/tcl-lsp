# #3261: Standalone runtime: a member command from a later release blocks the global `set` and `unset`
proc ::tcl::array::mine {} {array set a {k v}; set a(k)}
puts [::tcl::array::mine]
puts [namespace eval ::tcl::array {set x 1}]
