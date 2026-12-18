# fixture 666: S-sink-3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set a:::b [string length abc]; if {$c} "puts \$a:::b"; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_666@@
