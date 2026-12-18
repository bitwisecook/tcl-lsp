# fixture 627: P-brace-arrelem
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_627 {} {set {a b}(c) 1; if 1 "puts \${a b}(c)"}
if {[catch {p_627} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_627@@
