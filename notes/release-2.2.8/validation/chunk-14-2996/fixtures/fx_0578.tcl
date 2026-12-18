# fixture 578: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_578 {} {set م 3; set م::z 4; if 1 "puts \$م::z"}
if {[catch {p_578} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_578@@
