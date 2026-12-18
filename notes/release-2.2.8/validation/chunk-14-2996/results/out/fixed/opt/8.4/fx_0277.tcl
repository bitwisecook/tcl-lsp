# fixture 277: P-whileq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_277 {} {set م 3; set i 0; while {$i < 1} "puts \$م; incr i"}
if {[catch {p_277} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_277@@
