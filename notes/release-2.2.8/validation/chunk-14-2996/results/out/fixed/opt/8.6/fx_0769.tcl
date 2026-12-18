# fixture 769: E-outer-infoex
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_769 {} {set ::g 3; }
p_769
if {[catch {info exists ::g} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_769@@
