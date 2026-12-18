# fixture 472: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_472 {} {set x 3; eval {puts $x::z}}
if {[catch {p_472} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_472@@
