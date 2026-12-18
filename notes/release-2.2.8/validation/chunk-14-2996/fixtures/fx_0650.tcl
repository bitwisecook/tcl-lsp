# fixture 650: P-esc-x24
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_650 {} {set x 3; if 1 "puts \x24x"}
if {[catch {p_650} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_650@@
