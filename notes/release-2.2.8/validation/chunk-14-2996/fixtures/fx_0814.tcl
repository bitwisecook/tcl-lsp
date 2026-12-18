# fixture 814: E-dyn-expr-fn
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_814 {} {set x 3; puts [expr {max($x, 1)}]}
if {[catch {p_814} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_814@@
