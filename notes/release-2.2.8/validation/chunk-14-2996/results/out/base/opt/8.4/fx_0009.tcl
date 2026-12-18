# fixture 9: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_9 {} {set x 3; puts [subst "\$x"]}
if {[catch {p_9} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_9@@
