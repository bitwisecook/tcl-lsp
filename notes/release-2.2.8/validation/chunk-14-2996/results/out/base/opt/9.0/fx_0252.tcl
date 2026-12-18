# fixture 252: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_252 {} {set ::::n::v 3; puts [expr {$::::n::v + 1}]}
if {[catch {p_252} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_252@@
