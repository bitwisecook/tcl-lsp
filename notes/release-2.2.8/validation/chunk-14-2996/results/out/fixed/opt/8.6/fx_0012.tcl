# fixture 12: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_12 {} {set x 3; puts [expr $x+1]}
if {[catch {p_12} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_12@@
