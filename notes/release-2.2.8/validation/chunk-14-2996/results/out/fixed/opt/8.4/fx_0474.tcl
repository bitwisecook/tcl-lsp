# fixture 474: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_474 {} {set x 3; if 1 "puts \$x(1)"}
if {[catch {p_474} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_474@@
