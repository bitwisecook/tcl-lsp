# fixture 192: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_192 {} {set a:: 3; puts $a::}
if {[catch {p_192} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_192@@
