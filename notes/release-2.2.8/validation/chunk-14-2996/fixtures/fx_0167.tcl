# fixture 167: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_167 {} {set a: 3; set i 0; while {$i < 1} "puts \$a:; incr i"}
if {[catch {p_167} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_167@@
