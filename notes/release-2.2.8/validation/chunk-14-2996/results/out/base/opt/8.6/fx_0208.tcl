# fixture 208: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_208 {} {set :a 3; puts [expr {$:a + 1}]}
if {[catch {p_208} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_208@@
