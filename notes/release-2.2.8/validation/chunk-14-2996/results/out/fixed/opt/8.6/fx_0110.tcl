# fixture 110: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_110 {} {set a:::b 3; puts [set a:::b]}
if {[catch {p_110} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_110@@
