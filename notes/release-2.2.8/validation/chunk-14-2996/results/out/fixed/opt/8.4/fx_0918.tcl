# fixture 918: E-loopcarried
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set م 0; for {set i 0} {$i < 3} {incr i} {eval "set م \[expr {\$م + 1}\]"}; return [eval "set م"]}
if {[catch {F} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_918@@
