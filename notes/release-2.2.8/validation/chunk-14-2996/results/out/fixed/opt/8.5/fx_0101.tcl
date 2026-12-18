# fixture 101: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_101 {} {set a:::b 3; set i 0; while {$i < 1} "puts \$a:::b; incr i"}
if {[catch {p_101} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_101@@
