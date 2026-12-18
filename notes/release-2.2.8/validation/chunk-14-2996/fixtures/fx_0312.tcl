# fixture 312: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_312 {} {set café 3; uplevel 0 {puts $café}}
if {[catch {p_312} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_312@@
