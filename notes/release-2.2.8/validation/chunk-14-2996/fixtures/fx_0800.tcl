# fixture 800: E-dyn-append
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_800 {} {set x 3; append x 4; puts [subst {$x}]}
if {[catch {p_800} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_800@@
