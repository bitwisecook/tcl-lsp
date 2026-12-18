# fixture 670: S-sink-7
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set x [string length abc]; if {$c} {puts [subst {$x}]} else {puts no}; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_670@@
