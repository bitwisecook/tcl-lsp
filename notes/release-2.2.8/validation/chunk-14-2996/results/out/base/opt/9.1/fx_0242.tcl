# fixture 242: P-setcmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_242 {} {set a:b 3; puts [set a:b]}
if {[catch {p_242} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_242@@
