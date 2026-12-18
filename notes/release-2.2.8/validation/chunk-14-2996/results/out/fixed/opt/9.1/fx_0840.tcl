# fixture 840: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_840 {} {set a 3; if 1 "puts \$aم"}
if {[catch {p_840} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_840@@
