# fixture 899: E-84-array
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_899 {} {set a::م(k) 1; if 1 "puts \$a::م(k)"}
if {[catch {p_899} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_899@@
