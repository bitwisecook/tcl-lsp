# fixture 710: N-rel-deep
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_710 {} {set a::b::c::d 3; puts $a::b::c::d}
if {[catch {p_710} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_710@@
