# fixture 356: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_356 {} {set a1_b2 3; puts [subst "\$a1_b2"]}
if {[catch {p_356} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_356@@
