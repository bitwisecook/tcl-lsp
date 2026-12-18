# fixture 870: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_870 {} {set é 3; puts [subst "\$é"]}
if {[catch {p_870} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_870@@
