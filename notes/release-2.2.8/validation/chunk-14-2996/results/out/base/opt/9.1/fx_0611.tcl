# fixture 611: P-brace-col
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_611 {} {set {a:b} 1; if 1 "puts \${a:b}"}
if {[catch {p_611} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_611@@
