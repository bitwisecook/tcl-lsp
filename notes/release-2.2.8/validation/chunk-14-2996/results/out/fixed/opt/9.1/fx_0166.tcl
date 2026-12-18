# fixture 166: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_166 {} {; puts [expr $a:+1]}
if {[catch {p_166} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_166@@
