# fixture 484: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_484 {} {set x 3; eval {puts $x_}}
if {[catch {p_484} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_484@@
