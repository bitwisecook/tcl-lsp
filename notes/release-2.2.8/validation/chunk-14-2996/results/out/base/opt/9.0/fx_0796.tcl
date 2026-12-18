# fixture 796: E-dyn-info
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_796 {} {set x 3; puts [info exists x]}
if {[catch {p_796} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_796@@
