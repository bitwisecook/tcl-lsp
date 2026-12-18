# fixture 380: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_380 {} {set привет 3; puts [subst "\$привет"]}
if {[catch {p_380} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_380@@
