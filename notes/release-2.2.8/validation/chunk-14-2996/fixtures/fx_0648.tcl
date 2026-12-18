# fixture 648: P-esc-uni
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_648 {} {set x 3; if 1 "puts \u0024x"}
if {[catch {p_648} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_648@@
