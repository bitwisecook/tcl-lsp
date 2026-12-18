# fixture 621: P-brace-na2
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_621 {} {set {a م} 1; if 1 "puts \${a م}"}
if {[catch {p_621} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_621@@
