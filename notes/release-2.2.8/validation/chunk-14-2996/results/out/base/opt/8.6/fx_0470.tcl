# fixture 470: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_470 {} {set x 3; eval {puts $x:z}}
if {[catch {p_470} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_470@@
