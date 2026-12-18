# fixture 180: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_180 {} {set a:: 3; uplevel 0 {puts $a::}}
if {[catch {p_180} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_180@@
