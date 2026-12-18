# fixture 479: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_479 {} {set x 3; if 1 "puts \$x,"}
if {[catch {p_479} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_479@@
