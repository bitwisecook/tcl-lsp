# fixture 54: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_54 {} {set ::a::b 3; puts [expr {$::a::b + 1}]}
if {[catch {p_54} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_54@@
