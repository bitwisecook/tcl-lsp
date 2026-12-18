# fixture 392: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_392 {} {set é 3; puts [subst "\$é"]}
if {[catch {p_392} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_392@@
