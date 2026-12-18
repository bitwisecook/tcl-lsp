# fixture 308: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_308 {} {set متغير 3; puts [set متغير]}
if {[catch {p_308} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_308@@
