# fixture 895: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_895 {} {set x 3; puts $x変}
if {[catch {p_895} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_895@@
