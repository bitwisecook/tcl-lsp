# fixture 642: P-esc-brace-dollar
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_642 {} {set x 3; puts {$x}}
if {[catch {p_642} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_642@@
