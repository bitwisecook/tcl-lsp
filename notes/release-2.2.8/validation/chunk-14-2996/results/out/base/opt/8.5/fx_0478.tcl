# fixture 478: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_478 {} {set x 3; eval {puts $x)}}
if {[catch {p_478} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_478@@
