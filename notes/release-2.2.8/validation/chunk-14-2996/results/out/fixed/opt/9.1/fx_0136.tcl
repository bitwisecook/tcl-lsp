# fixture 136: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_136 {} {set ::a:::b 3; uplevel 0 {puts $::a:::b}}
if {[catch {p_136} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_136@@
