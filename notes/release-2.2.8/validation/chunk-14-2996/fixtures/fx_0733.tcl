# fixture 733: N-a3-2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_733 {} {set a:::b 3; puts $a:::b}
if {[catch {p_733} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_733@@
