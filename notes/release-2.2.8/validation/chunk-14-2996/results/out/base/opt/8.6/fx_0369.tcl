# fixture 369: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_369 {} {set a::b::c 3; puts [expr "\$a::b::c + 1"]}
if {[catch {p_369} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_369@@
