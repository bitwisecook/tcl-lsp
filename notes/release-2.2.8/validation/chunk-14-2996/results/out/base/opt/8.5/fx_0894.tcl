# fixture 894: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_894 {} {set x 3; puts [subst "\$x変"]}
if {[catch {p_894} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_894@@
