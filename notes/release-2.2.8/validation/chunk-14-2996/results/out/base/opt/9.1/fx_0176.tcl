# fixture 176: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_176 {} {set a: 3; puts [set a:]}
if {[catch {p_176} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_176@@
