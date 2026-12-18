# fixture 765: E-outer-infoex
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_765 {} {set a::b::c 3; }
p_765
if {[catch {info exists a::b::c} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_765@@
