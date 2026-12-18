# fixture 286: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_286 {} {set م 3; puts [set م]}
if {[catch {p_286} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_286@@
