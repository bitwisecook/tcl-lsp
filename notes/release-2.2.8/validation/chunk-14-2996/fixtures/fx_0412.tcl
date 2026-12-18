# fixture 412: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_412 {} {set م::a 3; puts "<$م::a>"}
if {[catch {p_412} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_412@@
