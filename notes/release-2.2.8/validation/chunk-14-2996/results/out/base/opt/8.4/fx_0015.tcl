# fixture 15: P-foreachq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_15 {} {set x 3; foreach e {1} "puts \$x"}
if {[catch {p_15} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_15@@
