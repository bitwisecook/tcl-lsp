# fixture 477: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_477 {} {set x 3; if 1 "puts \$x)"}
if {[catch {p_477} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_477@@
