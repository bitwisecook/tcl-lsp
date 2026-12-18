# fixture 848: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_848 {} {set š 3; if 1 "puts \$š"}
if {[catch {p_848} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_848@@
