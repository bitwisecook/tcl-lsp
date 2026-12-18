# fixture 13: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_13 {} {set x 3; set i 0; while {$i < 1} "puts \$x; incr i"}
if {[catch {p_13} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_13@@
