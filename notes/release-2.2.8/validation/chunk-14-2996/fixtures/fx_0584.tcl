# fixture 584: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_584 {} {set x 3; set x_ 4; if 1 "puts \$x_"}
if {[catch {p_584} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_584@@
