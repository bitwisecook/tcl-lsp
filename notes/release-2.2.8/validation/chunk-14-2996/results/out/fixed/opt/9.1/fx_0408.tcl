# fixture 408: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_408 {} {; eval {puts $م::a}}
if {[catch {p_408} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_408@@
