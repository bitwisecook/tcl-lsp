# fixture 320: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_320 {} {set café 3; puts [expr $café+1]}
if {[catch {p_320} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_320@@
