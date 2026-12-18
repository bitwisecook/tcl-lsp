# fixture 864: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_864 {} {set 変 3; if 1 "puts \$変"}
if {[catch {p_864} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_864@@
