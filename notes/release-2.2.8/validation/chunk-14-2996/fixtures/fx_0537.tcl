# fixture 537: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_537 {} {set م 3; if 1 "puts \$م)"}
if {[catch {p_537} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_537@@
