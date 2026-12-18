# fixture 896: E-84-array
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_896 {} {set م(k) 1; if 1 "puts \$م(k)"}
if {[catch {p_896} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_896@@
