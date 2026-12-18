# fixture 341: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_341 {} {set 変数 3; puts [expr "\$変数 + 1"]}
if {[catch {p_341} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_341@@
