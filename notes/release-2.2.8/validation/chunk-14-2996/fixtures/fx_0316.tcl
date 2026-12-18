# fixture 316: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_316 {} {set café 3; puts [subst {$café}]}
if {[catch {p_316} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_316@@
