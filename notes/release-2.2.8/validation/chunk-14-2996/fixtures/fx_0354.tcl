# fixture 354: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_354 {} {set a1_b2 3; eval {puts $a1_b2}}
if {[catch {p_354} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_354@@
