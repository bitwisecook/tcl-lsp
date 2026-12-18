# fixture 405: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_405 {} {set a::م 3; puts [expr "\$a::م + 1"]}
if {[catch {p_405} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_405@@
