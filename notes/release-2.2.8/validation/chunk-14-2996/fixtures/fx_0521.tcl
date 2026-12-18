# fixture 521: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_521 {} {set a::b 3; if 1 "puts \$a::bx"}
if {[catch {p_521} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_521@@
