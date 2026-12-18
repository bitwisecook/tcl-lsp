# fixture 900: E-84-array
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_900 {} {set a:::b(k) 1; if 1 "puts \$a:::b(k)"}
if {[catch {p_900} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_900@@
