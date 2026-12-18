# fixture 100: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_100 {} {set a:::b 3; puts [expr $a:::b+1]}
if {[catch {p_100} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_100@@
