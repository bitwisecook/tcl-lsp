# fixture 512: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_512 {} {set a::b 3; eval {puts $a::b::z}}
if {[catch {p_512} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_512@@
