# fixture 340: P-exprb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_340 {} {set 変数 3; puts [expr {$変数 + 1}]}
if {[catch {p_340} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_340@@
