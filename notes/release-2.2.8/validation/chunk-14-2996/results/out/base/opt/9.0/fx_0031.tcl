# fixture 31: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_31 {} {set ::g 3; puts [subst "\$::g"]}
if {[catch {p_31} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_31@@
