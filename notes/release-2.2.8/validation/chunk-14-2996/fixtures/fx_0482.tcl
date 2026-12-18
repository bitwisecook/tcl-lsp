# fixture 482: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_482 {} {set x 3; eval {puts $xx}}
if {[catch {p_482} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_482@@
