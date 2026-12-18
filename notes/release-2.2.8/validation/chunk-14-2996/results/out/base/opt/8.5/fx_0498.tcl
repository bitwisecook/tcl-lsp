# fixture 498: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_498 {} {set a:::b 3; eval {puts $a:::b)}}
if {[catch {p_498} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_498@@
