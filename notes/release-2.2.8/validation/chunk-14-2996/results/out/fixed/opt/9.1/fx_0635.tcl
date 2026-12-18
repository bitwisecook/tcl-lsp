# fixture 635: P-brace-brk
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_635 {} {set {a[b} 1; eval {puts ${a[b}}}
if {[catch {p_635} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_635@@
