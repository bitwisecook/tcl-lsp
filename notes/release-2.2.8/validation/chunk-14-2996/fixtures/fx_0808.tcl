# fixture 808: E-dyn-uplevel-hash
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_808 {} {set x 3; uplevel #0 {puts [info exists x]}}
if {[catch {p_808} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_808@@
