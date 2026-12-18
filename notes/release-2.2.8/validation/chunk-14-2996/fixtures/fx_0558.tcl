# fixture 558: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_558 {} {set café 3; eval {puts $café)}}
if {[catch {p_558} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_558@@
