# fixture 582: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_582 {} {set x 3; set x:z 4; if 1 "puts \$x:z"}
if {[catch {p_582} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_582@@
