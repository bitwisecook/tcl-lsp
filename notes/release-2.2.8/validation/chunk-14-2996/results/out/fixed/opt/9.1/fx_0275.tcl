# fixture 275: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_275 {} {; puts [expr "\$م + 1"]}
if {[catch {p_275} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_275@@
