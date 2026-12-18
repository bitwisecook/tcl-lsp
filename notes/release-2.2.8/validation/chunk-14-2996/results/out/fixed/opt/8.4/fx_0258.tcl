# fixture 258: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_258 {} {set ::::n::v 3; puts $::::n::v}
if {[catch {p_258} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_258@@
