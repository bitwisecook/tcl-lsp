# fixture 372: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_372 {} {set a::: 3; eval {puts $a:::}}
if {[catch {p_372} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_372@@
