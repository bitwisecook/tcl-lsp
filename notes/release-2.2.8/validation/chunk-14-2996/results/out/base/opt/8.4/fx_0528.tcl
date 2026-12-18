# fixture 528: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_528 {} {set م 3; eval {puts $م-z}}
if {[catch {p_528} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_528@@
