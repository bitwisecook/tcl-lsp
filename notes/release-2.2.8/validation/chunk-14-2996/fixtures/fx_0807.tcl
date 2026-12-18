# fixture 807: E-dyn-namespace-upvar
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_807 {} {set x 3; namespace eval a {variable v 1}; puts [set a::v]}
if {[catch {p_807} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_807@@
