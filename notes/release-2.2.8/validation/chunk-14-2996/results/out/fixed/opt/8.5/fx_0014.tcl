# fixture 14: P-forq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_14 {} {set x 3; for {set i 0} {$i < 1} {incr i} "puts \$x"}
if {[catch {p_14} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_14@@
