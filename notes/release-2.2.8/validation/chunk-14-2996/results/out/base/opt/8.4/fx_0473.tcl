# fixture 473: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_473 {} {set x 3; if 1 "puts \$x("}
if {[catch {p_473} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_473@@
