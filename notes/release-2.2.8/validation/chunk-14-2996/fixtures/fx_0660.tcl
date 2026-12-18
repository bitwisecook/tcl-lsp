# fixture 660: P-dollar-3colon-only
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_660 {} {set x 3; if 1 "puts \$:::"}
if {[catch {p_660} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_660@@
