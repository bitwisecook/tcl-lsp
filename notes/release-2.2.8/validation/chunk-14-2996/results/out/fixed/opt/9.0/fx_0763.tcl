# fixture 763: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_763 {} {set a::b::c 3; }
p_763
if {[catch {set x $a::b::c} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_763@@
