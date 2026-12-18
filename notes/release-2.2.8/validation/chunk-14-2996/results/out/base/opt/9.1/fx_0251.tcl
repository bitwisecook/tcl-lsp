# fixture 251: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_251 {} {set ::::n::v 3; puts [subst "\$::::n::v"]}
if {[catch {p_251} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_251@@
