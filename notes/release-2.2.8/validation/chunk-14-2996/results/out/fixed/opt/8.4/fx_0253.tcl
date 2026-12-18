# fixture 253: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_253 {} {set ::::n::v 3; puts [expr "\$::::n::v + 1"]}
if {[catch {p_253} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_253@@
