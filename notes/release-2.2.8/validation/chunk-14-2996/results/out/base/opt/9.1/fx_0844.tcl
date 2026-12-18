# fixture 844: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_844 {} {set a 3; if 1 "puts \$aت"}
if {[catch {p_844} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_844@@
