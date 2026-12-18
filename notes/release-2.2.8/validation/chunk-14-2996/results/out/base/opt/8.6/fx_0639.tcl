# fixture 639: P-esc-dollar
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_639 {} {set x 3; if 1 "puts \\\$x"}
if {[catch {p_639} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_639@@
