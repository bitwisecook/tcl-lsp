# fixture 518: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_518 {} {set a::b 3; eval {puts $a::b)}}
if {[catch {p_518} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_518@@
