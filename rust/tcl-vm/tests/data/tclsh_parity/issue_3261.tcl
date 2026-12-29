# #3261: Standalone runtime: a member command from a later release blocks the global `set` and `unset`
namespace eval ::tcl::array {}
proc ::tcl::array::mine {} {array set a {k v}; set a(k)}
puts [catch {::tcl::array::mine} m]$m
puts [namespace eval ::tcl::array {set x 1}]
