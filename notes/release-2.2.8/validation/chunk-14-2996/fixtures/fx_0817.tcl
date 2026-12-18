# fixture 817: E-dyn-switch-b
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_817 {} {set x 3; switch 1 {1 {puts $x}}}
if {[catch {p_817} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_817@@
