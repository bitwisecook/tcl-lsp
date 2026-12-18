# fixture 669: S-sink-6
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set م [string length abc]; if {$c} {eval {puts $متغير}}; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_669@@
