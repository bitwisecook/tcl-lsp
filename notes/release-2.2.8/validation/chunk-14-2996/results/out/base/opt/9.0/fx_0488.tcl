# fixture 488: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_488 {} {set a:::b 3; eval {puts $a:::b-z}}
if {[catch {p_488} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_488@@
