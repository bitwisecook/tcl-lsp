# fixture 633: P-brace-tab
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_633 {} {set {a	b} 1; if 1 "puts \${a	b}"}
if {[catch {p_633} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_633@@
