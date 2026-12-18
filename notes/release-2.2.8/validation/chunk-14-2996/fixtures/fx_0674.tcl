# fixture 674: S-sink-11
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set caf 1; set café [string length abc]; if {$c} "puts \$café"; return}
if {[catch {catch {F 1} r; puts $r; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_674@@
