# fixture 659: P-dollar-colon-only
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_659 {} {set x 3; if 1 "puts \$::"}
if {[catch {p_659} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_659@@
