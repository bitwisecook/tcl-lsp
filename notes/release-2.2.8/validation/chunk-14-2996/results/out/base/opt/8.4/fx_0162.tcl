# fixture 162: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_162 {} {set a: 3; puts [subst {$a:}]}
if {[catch {p_162} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_162@@
