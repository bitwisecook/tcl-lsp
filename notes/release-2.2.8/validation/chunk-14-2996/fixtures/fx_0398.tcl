# fixture 398: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_398 {} {set 😀 3; puts [subst "\$😀"]}
if {[catch {p_398} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_398@@
