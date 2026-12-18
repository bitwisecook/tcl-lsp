# fixture 609: P-brace-sp
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_609 {} {set {a b} 1; if 1 "puts \${a b}"}
if {[catch {p_609} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_609@@
