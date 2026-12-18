# fixture 358: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_358 {} {set a1_b2 3; puts "<$a1_b2>"}
if {[catch {p_358} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_358@@
