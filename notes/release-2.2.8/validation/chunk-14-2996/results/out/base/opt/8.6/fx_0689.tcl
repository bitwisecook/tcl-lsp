# fixture 689: S-sink-26
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set long_variable_name 5; return [eval "expr \$long_variable_name"]}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_689@@
