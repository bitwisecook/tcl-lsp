# fixture 856: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_856 {} {set ł 3; if 1 "puts \$ł"}
if {[catch {p_856} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_856@@
