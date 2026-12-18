# fixture 832: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_832 {} {set م 3; if 1 "puts \$مت"}
if {[catch {p_832} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_832@@
