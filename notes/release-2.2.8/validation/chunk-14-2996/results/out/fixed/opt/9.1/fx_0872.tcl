# fixture 872: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_872 {} {set caf 3; if 1 "puts \$café"}
if {[catch {p_872} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_872@@
