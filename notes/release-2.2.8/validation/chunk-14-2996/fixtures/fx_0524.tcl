# fixture 524: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_524 {} {set a::b 3; eval {puts $a::b_}}
if {[catch {p_524} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_524@@
