# fixture 677: S-sink-14
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set x [expr {1+2}]; switch $c 1 "puts \$x" default {puts d}; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_677@@
