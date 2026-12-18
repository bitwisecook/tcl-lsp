# fixture 779: E-outer-direct
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_779 {} {set م::a 3; }
p_779
if {[catch {set x $م::a} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_779@@
