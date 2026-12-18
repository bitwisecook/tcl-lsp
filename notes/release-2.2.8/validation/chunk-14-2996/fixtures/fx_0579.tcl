# fixture 579: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_579 {} {set م 3; set م_ 4; if 1 "puts \$م_"}
if {[catch {p_579} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_579@@
