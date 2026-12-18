# fixture 862: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_862 {} {set 数 3; puts [subst "\$数"]}
if {[catch {p_862} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_862@@
