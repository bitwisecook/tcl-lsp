# fixture 368: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_368 {} {set a::b::c 3; puts [subst "\$a::b::c"]}
if {[catch {p_368} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_368@@
