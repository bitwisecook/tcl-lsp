# fixture 538: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_538 {} {set م 3; eval {puts $م)}}
if {[catch {p_538} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_538@@
