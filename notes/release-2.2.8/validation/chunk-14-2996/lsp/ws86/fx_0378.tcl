# tcl-dialect: tcl8.6
# fixture 378: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_378 {} {set привет 3; eval {puts $привет}}
if {[catch {p_378} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_378@@
