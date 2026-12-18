# fixture 830: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_830 {} {set م 3; puts [subst "\$م"]}
if {[catch {p_830} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_830@@
