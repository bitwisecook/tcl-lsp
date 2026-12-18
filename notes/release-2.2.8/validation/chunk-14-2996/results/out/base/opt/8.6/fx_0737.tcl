# fixture 737: N-a3-4
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_737 {} {set a:::b 3; puts [info exists a:::b]}
if {[catch {p_737} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_737@@
