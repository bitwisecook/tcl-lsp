# fixture 535: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_535 {} {set م 3; eval {puts $م(1)}}
if {[catch {p_535} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_535@@
