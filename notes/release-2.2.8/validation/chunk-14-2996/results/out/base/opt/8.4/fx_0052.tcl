# fixture 52: P-substb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_52 {} {set ::a::b 3; puts [subst {$::a::b}]}
if {[catch {p_52} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_52@@
