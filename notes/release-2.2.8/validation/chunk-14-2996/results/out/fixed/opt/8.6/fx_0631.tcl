# fixture 631: P-brace-nsarr
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_631 {} {set a::b(c) 1; if 1 "puts \${a::b}(c)"}
if {[catch {p_631} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_631@@
