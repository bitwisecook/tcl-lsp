# fixture 141: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_141 {} {set ::a:::b 3; puts [subst "\$::a:::b"]}
if {[catch {p_141} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_141@@
