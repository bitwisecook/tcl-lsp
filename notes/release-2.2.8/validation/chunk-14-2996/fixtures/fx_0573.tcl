# fixture 573: P-ifq-neighbour
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_573 {} {set a::b 3; set a::b::z 4; if 1 "puts \$a::b::z"}
if {[catch {p_573} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_573@@
