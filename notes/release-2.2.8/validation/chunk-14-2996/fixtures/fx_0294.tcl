# fixture 294: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_294 {} {set متغير 3; puts [subst {$متغير}]}
if {[catch {p_294} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_294@@
