# fixture 532: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_532 {} {set م 3; eval {puts $م::z}}
if {[catch {p_532} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_532@@
