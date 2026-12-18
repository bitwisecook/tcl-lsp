# fixture 735: N-a3-3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_735 {} {set a:::b 3; puts [expr {$a:::b}]}
if {[catch {p_735} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_735@@
