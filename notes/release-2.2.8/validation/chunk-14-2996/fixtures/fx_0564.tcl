# fixture 564: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_564 {} {set café 3; eval {puts $café_}}
if {[catch {p_564} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_564@@
