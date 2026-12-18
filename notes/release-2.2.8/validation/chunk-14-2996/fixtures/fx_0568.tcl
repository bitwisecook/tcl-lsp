# fixture 568: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_568 {} {set a:::b 3; set a:::b::z 4; if 1 "puts \$a:::b::z"}
if {[catch {p_568} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_568@@
