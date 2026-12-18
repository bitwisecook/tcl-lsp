# fixture 188: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_188 {} {set a:: 3; puts [expr $a::+1]}
if {[catch {p_188} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_188@@
