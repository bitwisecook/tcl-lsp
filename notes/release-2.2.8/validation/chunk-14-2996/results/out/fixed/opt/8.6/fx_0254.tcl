# fixture 254: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_254 {} {set ::::n::v 3; puts [expr $::::n::v+1]}
if {[catch {p_254} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_254@@
