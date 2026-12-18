# fixture 495: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_495 {} {set a:::b 3; eval {puts $a:::b(1)}}
if {[catch {p_495} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_495@@
