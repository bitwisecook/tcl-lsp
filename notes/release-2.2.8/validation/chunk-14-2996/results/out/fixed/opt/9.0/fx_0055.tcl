# fixture 55: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_55 {} {set ::a::b 3; puts [expr "\$::a::b + 1"]}
if {[catch {p_55} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_55@@
