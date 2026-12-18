# fixture 11: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_11 {} {set x 3; puts [expr "\$x + 1"]}
if {[catch {p_11} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_11@@
