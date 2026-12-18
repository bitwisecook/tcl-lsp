# fixture 615: P-brace-3col
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_615 {} {set {a:::b} 1; if 1 "puts \${a:::b}"}
if {[catch {p_615} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_615@@
