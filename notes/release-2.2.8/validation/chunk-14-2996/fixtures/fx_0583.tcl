# fixture 583: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_583 {} {set x 3; set x::z 4; if 1 "puts \$x::z"}
if {[catch {p_583} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_583@@
