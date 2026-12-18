# fixture 375: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_375 {} {set a::: 3; puts [expr "\$a::: + 1"]}
if {[catch {p_375} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_375@@
