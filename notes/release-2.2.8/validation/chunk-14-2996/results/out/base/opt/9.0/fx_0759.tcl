# fixture 759: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_759 {} {set ::a::b 3; }
p_759
if {[catch {set x $::a::b} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_759@@
