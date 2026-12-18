# fixture 420: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_420 {} {set a:::b:::c 3; eval {puts $a:::b:::c}}
if {[catch {p_420} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_420@@
