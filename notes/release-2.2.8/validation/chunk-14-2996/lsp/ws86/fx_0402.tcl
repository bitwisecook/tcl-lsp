# tcl-dialect: tcl8.6
# fixture 402: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_402 {} {set a::م 3; eval {puts $a::م}}
if {[catch {p_402} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_402@@
