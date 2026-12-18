# fixture 508: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_508 {} {set a::b 3; eval {puts $a::b-z}}
if {[catch {p_508} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_508@@
