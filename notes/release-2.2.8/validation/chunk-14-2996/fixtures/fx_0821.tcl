# fixture 821: E-dyn-format
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_821 {} {set x 3; puts [format %s $x]}
if {[catch {p_821} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_821@@
