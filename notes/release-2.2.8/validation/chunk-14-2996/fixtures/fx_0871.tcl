# fixture 871: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_871 {} {set é 3; puts $é}
if {[catch {p_871} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_871@@
