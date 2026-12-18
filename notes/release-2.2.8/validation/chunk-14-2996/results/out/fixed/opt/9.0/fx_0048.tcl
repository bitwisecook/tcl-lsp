# fixture 48: P-uplb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_48 {} {set ::a::b 3; uplevel 0 {puts $::a::b}}
if {[catch {p_48} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_48@@
