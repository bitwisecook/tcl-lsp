# fixture 399: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_399 {} {; puts [expr "\$😀 + 1"]}
if {[catch {p_399} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_399@@
