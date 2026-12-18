# fixture 810: E-dyn-subst-nested2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_810 {} {set x 3; puts [subst {[expr {$x + 1}]}]}
if {[catch {p_810} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_810@@
