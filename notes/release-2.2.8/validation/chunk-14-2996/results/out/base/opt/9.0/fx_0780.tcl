# fixture 780: E-outer-quoted
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_780 {} {set م::a 3; }
p_780
if {[catch {if 1 "set x \$م::a"} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_780@@
