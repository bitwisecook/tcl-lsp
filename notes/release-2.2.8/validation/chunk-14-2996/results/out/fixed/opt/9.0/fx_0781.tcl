# fixture 781: E-outer-infoex
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_781 {} {set م::a 3; }
p_781
if {[catch {info exists م::a} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_781@@
