# fixture 678: S-sink-15
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set x [expr {1+2}]; if {$c} {uplevel 0 "puts \$x"}; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_678@@
