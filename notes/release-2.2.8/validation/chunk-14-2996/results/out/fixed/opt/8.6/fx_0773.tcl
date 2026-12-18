# fixture 773: E-outer-infoex
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_773 {} {set ::::a::b 3; }
p_773
if {[catch {info exists ::::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_773@@
