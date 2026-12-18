# fixture 544: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_544 {} {set م 3; eval {puts $م_}}
if {[catch {p_544} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_544@@
