# fixture 514: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_514 {} {set a::b 3; if 1 "puts \$a::b(1)"}
if {[catch {p_514} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_514@@
