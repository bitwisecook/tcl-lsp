# fixture 393: P-exprq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_393 {} {set é 3; puts [expr "\$é + 1"]}
if {[catch {p_393} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_393@@
