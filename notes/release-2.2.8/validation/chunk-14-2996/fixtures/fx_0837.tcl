# fixture 837: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_837 {} {set م 3; eval {puts $مم}}
if {[catch {p_837} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_837@@
