# fixture 319: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_319 {} {set café 3; puts [expr "\$café + 1"]}
if {[catch {p_319} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_319@@
