# fixture 643: P-esc-lit-in-subst
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_643 {} {set x 3; puts [subst {\$x}]}
if {[catch {p_643} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_643@@
