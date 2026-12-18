# fixture 486: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_486 {} {set a:::b 3; eval {puts $a:::b.z}}
if {[catch {p_486} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_486@@
