# fixture 536: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_536 {} {set م 3; if 1 "puts \$م[expr 1]"}
if {[catch {p_536} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_536@@
