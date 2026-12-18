# fixture 96: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_96 {} {set a:::b 3; puts [subst {$a:::b}]}
if {[catch {p_96} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_96@@
