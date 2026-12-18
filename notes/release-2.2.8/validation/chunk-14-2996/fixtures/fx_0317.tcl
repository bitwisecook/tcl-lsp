# fixture 317: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_317 {} {set café 3; puts [subst "\$café"]}
if {[catch {p_317} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_317@@
