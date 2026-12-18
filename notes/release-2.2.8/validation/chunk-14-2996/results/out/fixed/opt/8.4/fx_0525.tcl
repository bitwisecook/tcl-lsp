# fixture 525: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_525 {} {set م 3; if 1 "puts \$م.z"}
if {[catch {p_525} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_525@@
