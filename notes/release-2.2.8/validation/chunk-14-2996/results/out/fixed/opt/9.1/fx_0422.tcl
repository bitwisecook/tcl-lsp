# fixture 422: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_422 {} {set a:::b:::c 3; puts [subst "\$a:::b:::c"]}
if {[catch {p_422} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_422@@
