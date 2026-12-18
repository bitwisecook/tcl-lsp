# fixture 912: E-loopcarried
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set ::a:::b 0; for {set i 0} {$i < 3} {incr i} {eval "set ::a:::b \[expr {\$::a:::b + 1}\]"}; return [eval "set ::a:::b"]}
if {[catch {F} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_912@@
