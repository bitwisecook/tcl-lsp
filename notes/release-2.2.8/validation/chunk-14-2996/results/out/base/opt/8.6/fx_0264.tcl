# fixture 264: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_264 {} {set ::::n::v 3; puts [set ::::n::v]}
if {[catch {p_264} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_264@@
