# fixture 494: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_494 {} {set a:::b 3; if 1 "puts \$a:::b(1)"}
if {[catch {p_494} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_494@@
