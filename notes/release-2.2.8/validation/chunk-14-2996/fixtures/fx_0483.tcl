# fixture 483: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_483 {} {set x 3; if 1 "puts \$x_"}
if {[catch {p_483} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_483@@
