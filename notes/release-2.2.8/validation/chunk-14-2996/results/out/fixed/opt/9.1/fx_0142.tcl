# fixture 142: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_142 {} {set ::a:::b 3; puts [expr {$::a:::b + 1}]}
if {[catch {p_142} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_142@@
