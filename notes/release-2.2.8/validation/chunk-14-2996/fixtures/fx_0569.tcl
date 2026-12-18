# fixture 569: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_569 {} {set a:::b 3; set a:::b_ 4; if 1 "puts \$a:::b_"}
if {[catch {p_569} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_569@@
