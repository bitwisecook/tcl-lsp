# fixture 897: E-84-array
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_897 {} {set a(k) 1; if 1 "puts \$aم(k)"}
if {[catch {p_897} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_897@@
