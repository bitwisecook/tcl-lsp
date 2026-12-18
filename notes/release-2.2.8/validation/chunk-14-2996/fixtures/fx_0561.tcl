# fixture 561: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_561 {} {set café 3; if 1 "puts \$caféx"}
if {[catch {p_561} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_561@@
