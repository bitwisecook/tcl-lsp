# fixture 809: E-dyn-subst-nested
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_809 {} {set x 3; set y x; puts [subst {[set $y]}]}
if {[catch {p_809} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_809@@
