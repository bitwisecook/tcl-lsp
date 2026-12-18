# fixture 510: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_510 {} {set a::b 3; eval {puts $a::b:z}}
if {[catch {p_510} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_510@@
