# fixture 404: P-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_404 {} {set a::م 3; puts [subst "\$a::م"]}
if {[catch {p_404} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_404@@
