# fixture 410: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_410 {} {set م::a 3; puts [subst "\$م::a"]}
if {[catch {p_410} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_410@@
