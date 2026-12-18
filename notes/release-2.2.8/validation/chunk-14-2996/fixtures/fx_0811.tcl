# fixture 811: E-dyn-list
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_811 {} {set x 3; puts [list $x $x]}
if {[catch {p_811} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_811@@
