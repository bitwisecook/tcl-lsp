# fixture 297: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_297 {} {set متغير 3; puts [expr "\$متغير + 1"]}
if {[catch {p_297} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_297@@
