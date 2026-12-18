# fixture 543: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_543 {} {set م 3; if 1 "puts \$م_"}
if {[catch {p_543} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_543@@
