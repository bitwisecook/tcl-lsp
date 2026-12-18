# fixture 88: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_88 {} {set a::b 3; puts [set a::b]}
if {[catch {p_88} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_88@@
