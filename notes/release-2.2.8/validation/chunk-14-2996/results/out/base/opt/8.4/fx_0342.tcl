# fixture 342: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_342 {} {; puts [expr $変数+1]}
if {[catch {p_342} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_342@@
