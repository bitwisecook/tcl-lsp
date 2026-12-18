# fixture 194: P-nest1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_194 {} {set a:: 3; puts "[subst "\$a::"]"}
if {[catch {p_194} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_194@@
