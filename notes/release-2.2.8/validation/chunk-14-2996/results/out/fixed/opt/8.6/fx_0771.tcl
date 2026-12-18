# fixture 771: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_771 {} {set ::::a::b 3; }
p_771
if {[catch {set x $::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_771@@
