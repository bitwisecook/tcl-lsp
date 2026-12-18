# fixture 619: P-brace-na
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_619 {} {set {م} 1; if 1 "puts \${م}"}
if {[catch {p_619} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_619@@
