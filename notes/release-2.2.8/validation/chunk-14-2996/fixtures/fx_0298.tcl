# fixture 298: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_298 {} {set متغير 3; puts [expr $متغير+1]}
if {[catch {p_298} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_298@@
