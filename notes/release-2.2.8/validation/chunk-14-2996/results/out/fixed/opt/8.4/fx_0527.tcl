# fixture 527: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_527 {} {set م 3; if 1 "puts \$م-z"}
if {[catch {p_527} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_527@@
