# fixture 164: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_164 {} {set a: 3; puts [expr {$a: + 1}]}
if {[catch {p_164} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_164@@
