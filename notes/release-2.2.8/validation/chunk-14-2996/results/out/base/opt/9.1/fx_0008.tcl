# fixture 8: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_8 {} {set x 3; puts [subst {$x}]}
if {[catch {p_8} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_8@@
