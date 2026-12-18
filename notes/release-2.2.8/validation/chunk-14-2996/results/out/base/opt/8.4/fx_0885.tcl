# fixture 885: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_885 {} {set مم 3; eval {puts $مم}}
if {[catch {p_885} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_885@@
