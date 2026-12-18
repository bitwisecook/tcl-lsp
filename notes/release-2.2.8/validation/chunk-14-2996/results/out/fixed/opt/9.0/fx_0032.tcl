# fixture 32: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_32 {} {set ::g 3; puts [expr {$::g + 1}]}
if {[catch {p_32} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_32@@
