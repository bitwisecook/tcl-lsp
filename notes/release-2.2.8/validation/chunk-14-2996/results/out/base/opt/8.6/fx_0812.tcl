# fixture 812: E-dyn-expr-cmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_812 {} {set x 3; puts [expr {[set x] + 1}]}
if {[catch {p_812} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_812@@
