# fixture 185: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_185 {} {set a:: 3; puts [subst "\$a::"]}
if {[catch {p_185} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_185@@
