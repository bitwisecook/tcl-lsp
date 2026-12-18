# fixture 330: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_330 {} {set café 3; puts [set café]}
if {[catch {p_330} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_330@@
