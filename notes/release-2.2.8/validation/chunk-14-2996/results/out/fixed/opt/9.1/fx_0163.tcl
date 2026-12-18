# fixture 163: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_163 {} {set a: 3; puts [subst "\$a:"]}
if {[catch {p_163} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_163@@
