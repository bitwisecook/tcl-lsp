# fixture 916: E-sink-colonrun
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set م [string length abc]; if {$c} "puts \$م"; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_916@@
