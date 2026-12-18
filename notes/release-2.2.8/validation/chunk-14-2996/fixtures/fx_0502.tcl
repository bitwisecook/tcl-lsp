# fixture 502: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_502 {} {set a:::b 3; eval {puts $a:::bx}}
if {[catch {p_502} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_502@@
