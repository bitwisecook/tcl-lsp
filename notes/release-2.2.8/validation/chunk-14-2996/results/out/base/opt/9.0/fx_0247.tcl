# fixture 247: P-uplq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_247 {} {set ::::n::v 3; uplevel 0 "puts \$::::n::v"}
if {[catch {p_247} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_247@@
