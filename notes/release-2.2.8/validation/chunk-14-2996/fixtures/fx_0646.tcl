# fixture 646: P-esc-cmd2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_646 {} {set x 3; if 1 "puts \[set x\]"}
if {[catch {p_646} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_646@@
