# fixture 357: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_357 {} {set a1_b2 3; puts [expr "\$a1_b2 + 1"]}
if {[catch {p_357} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_357@@
