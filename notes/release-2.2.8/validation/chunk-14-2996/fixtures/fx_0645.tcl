# fixture 645: P-esc-cmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_645 {} {set x 3; puts [subst {\[set x\]}]}
if {[catch {p_645} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_645@@
