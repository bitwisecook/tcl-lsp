# fixture 801: E-dyn-incr
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_801 {} {set x 3; incr x; if 1 "puts \$x"}
if {[catch {p_801} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_801@@
