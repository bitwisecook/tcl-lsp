# fixture 822: E-dyn-cmd-subst-dollar
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_822 {} {set x 3; puts [string length "$x"]}
if {[catch {p_822} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_822@@
