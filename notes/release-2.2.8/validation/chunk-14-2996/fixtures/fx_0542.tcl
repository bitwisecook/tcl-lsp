# fixture 542: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_542 {} {set م 3; eval {puts $مx}}
if {[catch {p_542} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_542@@
