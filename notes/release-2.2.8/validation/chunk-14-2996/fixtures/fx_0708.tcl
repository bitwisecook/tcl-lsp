# fixture 708: N-rel3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_708 {} {set a::b 3; puts $a::b}
if {[catch {p_708} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_708@@
