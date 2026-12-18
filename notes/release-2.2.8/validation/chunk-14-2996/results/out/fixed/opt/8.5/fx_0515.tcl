# fixture 515: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_515 {} {set a::b 3; eval {puts $a::b(1)}}
if {[catch {p_515} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_515@@
