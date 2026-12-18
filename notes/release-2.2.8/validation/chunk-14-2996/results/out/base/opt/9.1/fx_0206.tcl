# fixture 206: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_206 {} {set :a 3; puts [subst {$:a}]}
if {[catch {p_206} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_206@@
