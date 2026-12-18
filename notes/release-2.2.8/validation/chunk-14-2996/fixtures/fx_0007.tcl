# fixture 7: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_7 {} {set x 3; catch {puts $x} r; puts "r=$r"}
if {[catch {p_7} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_7@@
