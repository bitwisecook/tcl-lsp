# fixture 657: P-dollar-colon
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_657 {} {set x 3; if 1 "puts \$:x"}
if {[catch {p_657} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_657@@
