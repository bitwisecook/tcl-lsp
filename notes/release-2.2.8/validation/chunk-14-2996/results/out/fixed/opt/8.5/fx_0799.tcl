# fixture 799: E-dyn-trace
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_799 {} {set x 3; trace add variable x read {apply {{n1 n2 op} {puts traced}}}; puts ok}
if {[catch {p_799} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_799@@
