# fixture 785: E-outer-infoex
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_785 {} {set café::z 3; }
p_785
if {[catch {info exists café::z} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_785@@
