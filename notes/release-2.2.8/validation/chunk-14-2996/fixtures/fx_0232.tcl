# fixture 232: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_232 {} {set a:b 3; puts [expr $a:b+1]}
if {[catch {p_232} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_232@@
