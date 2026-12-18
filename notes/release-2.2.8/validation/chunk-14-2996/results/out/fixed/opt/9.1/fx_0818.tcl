# fixture 818: E-dyn-foreach-body
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_818 {} {set x 3; foreach i {1 2} "puts \$x\$i"}
if {[catch {p_818} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_818@@
