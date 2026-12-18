# fixture 831: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_831 {} {set م 3; puts $م}
if {[catch {p_831} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_831@@
