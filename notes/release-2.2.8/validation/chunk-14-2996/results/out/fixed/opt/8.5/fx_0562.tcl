# fixture 562: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_562 {} {; eval {puts $caféx}}
if {[catch {p_562} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_562@@
