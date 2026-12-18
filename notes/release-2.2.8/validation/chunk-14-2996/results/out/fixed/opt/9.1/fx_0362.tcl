# fixture 362: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_362 {} {set a:b:c 3; puts [subst "\$a:b:c"]}
if {[catch {p_362} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_362@@
