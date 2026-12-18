# fixture 834: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_834 {} {set م 3; puts [subst "\$مت"]}
if {[catch {p_834} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_834@@
