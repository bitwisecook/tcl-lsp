# fixture 880: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_880 {} {set šł 3; if 1 "puts \$šł"}
if {[catch {p_880} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_880@@
