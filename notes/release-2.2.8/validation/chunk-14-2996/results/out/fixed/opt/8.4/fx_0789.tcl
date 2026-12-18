# fixture 789: E-outer-infoex
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_789 {} {set a::::b 3; }
p_789
if {[catch {info exists a::::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_789@@
