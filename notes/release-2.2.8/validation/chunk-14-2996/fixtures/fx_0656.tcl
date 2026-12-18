# fixture 656: P-dollar-brack
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_656 {} {set x 3; if 1 "puts \$\[x\]"}
if {[catch {p_656} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_656@@
