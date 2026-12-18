# fixture 854: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_854 {} {set š 3; puts [subst "\$šx"]}
if {[catch {p_854} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_854@@
