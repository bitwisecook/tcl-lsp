# fixture 500: P-evalb+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_500 {} {set a:::b 3; eval {puts $a:::b,}}
if {[catch {p_500} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_500@@
