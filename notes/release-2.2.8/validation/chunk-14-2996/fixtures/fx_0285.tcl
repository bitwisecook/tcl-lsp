# fixture 285: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_285 {} {set م 3; if 1 {puts $م}}
if {[catch {p_285} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_285@@
