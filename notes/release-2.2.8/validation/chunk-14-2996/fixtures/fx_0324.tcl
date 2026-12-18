# fixture 324: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_324 {} {set café 3; puts $café}
if {[catch {p_324} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_324@@
