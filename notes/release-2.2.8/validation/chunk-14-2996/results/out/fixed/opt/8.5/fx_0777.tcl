# fixture 777: E-outer-infoex
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_777 {} {set n::v 3; }
p_777
if {[catch {info exists n::v} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_777@@
