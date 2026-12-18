# fixture 51: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_51 {} {set ::a::b 3; catch {puts $::a::b} r; puts "r=$r"}
if {[catch {p_51} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_51@@
