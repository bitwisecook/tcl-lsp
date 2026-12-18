# fixture 501: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_501 {} {set a:::b 3; if 1 "puts \$a:::bx"}
if {[catch {p_501} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_501@@
