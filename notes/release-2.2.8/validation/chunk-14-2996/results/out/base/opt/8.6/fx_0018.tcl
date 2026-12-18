# fixture 18: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_18 {} {set x 3; puts "[subst "\$x"]"}
if {[catch {p_18} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_18@@
