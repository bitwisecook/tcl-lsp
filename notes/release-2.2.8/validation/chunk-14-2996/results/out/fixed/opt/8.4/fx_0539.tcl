# fixture 539: P-ifq+sfx
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_539 {} {set م 3; if 1 "puts \$م,"}
if {[catch {p_539} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_539@@
