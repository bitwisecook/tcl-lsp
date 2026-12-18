# fixture 249: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_249 {} {set ::::n::v 3; catch {puts $::::n::v} r; puts "r=$r"}
if {[catch {p_249} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_249@@
