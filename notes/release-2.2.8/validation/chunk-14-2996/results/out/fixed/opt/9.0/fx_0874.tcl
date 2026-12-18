# fixture 874: E-84-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_874 {} {set caf 3; puts [subst "\$café"]}
if {[catch {p_874} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_874@@
