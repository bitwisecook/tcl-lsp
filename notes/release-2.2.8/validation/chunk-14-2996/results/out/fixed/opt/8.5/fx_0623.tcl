# fixture 623: P-brace-gl
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_623 {} {set {::g} 1; if 1 "puts \${::g}"}
if {[catch {p_623} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_623@@
