# fixture 522: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_522 {} {set a::b 3; eval {puts $a::bx}}
if {[catch {p_522} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_522@@
