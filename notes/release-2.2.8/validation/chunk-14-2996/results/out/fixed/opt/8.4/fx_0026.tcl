# fixture 26: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_26 {} {set ::g 3; uplevel 0 {puts $::g}}
if {[catch {p_26} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_26@@
