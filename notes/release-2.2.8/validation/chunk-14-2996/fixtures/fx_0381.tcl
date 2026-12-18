# fixture 381: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_381 {} {set привет 3; puts [expr "\$привет + 1"]}
if {[catch {p_381} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_381@@
