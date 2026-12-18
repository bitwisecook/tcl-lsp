# fixture 898: E-84-array
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_898 {} {set š(k) 1; if 1 "puts \$š(k)"}
if {[catch {p_898} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_898@@
