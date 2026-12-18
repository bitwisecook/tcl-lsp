# fixture 663: P-dollar-minus
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_663 {} {set x 3; if 1 "puts \$-x"}
if {[catch {p_663} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_663@@
