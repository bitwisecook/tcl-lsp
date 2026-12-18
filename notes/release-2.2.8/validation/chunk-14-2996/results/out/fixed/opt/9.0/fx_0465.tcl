# fixture 465: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_465 {} {set x 3; if 1 "puts \$x.z"}
if {[catch {p_465} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_465@@
