# fixture 75: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_75 {} {set a::b 3; puts [subst "\$a::b"]}
if {[catch {p_75} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_75@@
