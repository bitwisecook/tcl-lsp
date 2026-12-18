# fixture 268: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_268 {} {set م 3; uplevel 0 {puts $م}}
if {[catch {p_268} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_268@@
