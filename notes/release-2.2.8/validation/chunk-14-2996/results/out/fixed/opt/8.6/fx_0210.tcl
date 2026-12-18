# fixture 210: P-exprn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_210 {} {set :a 3; puts [expr $:a+1]}
if {[catch {p_210} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_210@@
