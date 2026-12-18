# fixture 662: P-dollar-dot
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_662 {} {set x 3; if 1 "puts \$.x"}
if {[catch {p_662} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_662@@
