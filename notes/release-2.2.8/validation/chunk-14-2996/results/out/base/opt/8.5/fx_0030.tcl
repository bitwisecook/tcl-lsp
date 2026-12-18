# fixture 30: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_30 {} {set ::g 3; puts [subst {$::g}]}
if {[catch {p_30} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_30@@
