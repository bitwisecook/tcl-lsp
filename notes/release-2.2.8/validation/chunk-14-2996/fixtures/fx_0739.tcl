# fixture 739: N-a3-5
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_739 {} {set a:::b 3; puts [subst {$a::: b}]}
if {[catch {p_739} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_739@@
