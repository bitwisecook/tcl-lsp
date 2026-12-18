# fixture 526: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_526 {} {set م 3; eval {puts $م.z}}
if {[catch {p_526} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_526@@
