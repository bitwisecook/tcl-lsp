# fixture 577: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_577 {} {set م 3; set م:z 4; if 1 "puts \$م:z"}
if {[catch {p_577} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_577@@
