# fixture 520: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_520 {} {set a::b 3; eval {puts $a::b,}}
if {[catch {p_520} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_520@@
