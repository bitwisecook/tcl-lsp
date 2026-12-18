# fixture 411: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_411 {} {set م::a 3; puts [expr "\$م::a + 1"]}
if {[catch {p_411} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_411@@
