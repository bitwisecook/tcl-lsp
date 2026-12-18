# fixture 884: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_884 {} {set مم 3; if 1 "puts \$مم"}
if {[catch {p_884} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_884@@
