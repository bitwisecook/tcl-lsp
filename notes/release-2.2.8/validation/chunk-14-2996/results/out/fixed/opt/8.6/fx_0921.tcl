# fixture 921: E-loopcarried
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set š 0; for {set i 0} {$i < 3} {incr i} {eval "set š \[expr {\$š + 1}\]"}; return [eval "set š"]}
if {[catch {F} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_921@@
