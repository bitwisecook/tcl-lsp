# fixture 717: N-abs3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_717 {} {set ::::a::b 3; if 1 "puts \$::::a::b"}
if {[catch {p_717} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_717@@
