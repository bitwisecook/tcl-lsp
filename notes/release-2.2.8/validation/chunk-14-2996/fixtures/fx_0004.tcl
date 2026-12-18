# fixture 4: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_4 {} {set x 3; uplevel 0 {puts $x}}
if {[catch {p_4} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_4@@
