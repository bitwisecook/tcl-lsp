# fixture 140: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_140 {} {set ::a:::b 3; puts [subst {$::a:::b}]}
if {[catch {p_140} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_140@@
