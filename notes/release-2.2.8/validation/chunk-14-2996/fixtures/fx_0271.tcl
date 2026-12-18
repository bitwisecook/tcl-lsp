# fixture 271: P-catb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_271 {} {set م 3; catch {puts $م} r; puts "r=$r"}
if {[catch {p_271} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_271@@
