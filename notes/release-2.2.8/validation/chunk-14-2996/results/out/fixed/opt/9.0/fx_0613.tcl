# fixture 613: P-brace-ns
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_613 {} {set {a::b} 1; if 1 "puts \${a::b}"}
if {[catch {p_613} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_613@@
