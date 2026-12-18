# fixture 22: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_22 {} {set x 3; puts [set x]}
if {[catch {p_22} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_22@@
