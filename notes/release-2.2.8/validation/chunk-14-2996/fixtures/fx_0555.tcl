# fixture 555: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_555 {} {set café 3; eval {puts $café(1)}}
if {[catch {p_555} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_555@@
