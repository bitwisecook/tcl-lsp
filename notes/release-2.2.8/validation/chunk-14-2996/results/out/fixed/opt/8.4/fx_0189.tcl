# fixture 189: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_189 {} {set a:: 3; set i 0; while {$i < 1} "puts \$a::; incr i"}
if {[catch {p_189} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_189@@
