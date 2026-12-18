# fixture 833: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_833 {} {set م 3; eval {puts $مت}}
if {[catch {p_833} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_833@@
