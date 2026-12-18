# fixture 228: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_228 {} {set a:b 3; puts [subst {$a:b}]}
if {[catch {p_228} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_228@@
