# fixture 644: P-esc-lit-in-subst2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_644 {} {set x 3; puts [subst "\\\$x"]}
if {[catch {p_644} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_644@@
