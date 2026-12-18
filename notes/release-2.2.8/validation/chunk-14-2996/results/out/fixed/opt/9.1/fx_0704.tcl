# fixture 704: N-rel1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_704 {} {set a::b 3; puts [set a::b]}
if {[catch {p_704} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_704@@
