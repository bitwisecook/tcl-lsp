# fixture 803: E-dyn-unset
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_803 {} {set x 3; if 1 "puts \$x; unset x"; puts [info exists x]}
if {[catch {p_803} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_803@@
