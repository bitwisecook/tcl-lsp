# fixture 517: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_517 {} {set a::b 3; if 1 "puts \$a::b)"}
if {[catch {p_517} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_517@@
