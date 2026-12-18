# fixture 295: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_295 {} {set متغير 3; puts [subst "\$متغير"]}
if {[catch {p_295} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_295@@
