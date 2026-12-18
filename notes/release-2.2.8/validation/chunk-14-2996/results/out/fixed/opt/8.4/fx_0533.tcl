# fixture 533: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_533 {} {set م 3; if 1 "puts \$م("}
if {[catch {p_533} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_533@@
