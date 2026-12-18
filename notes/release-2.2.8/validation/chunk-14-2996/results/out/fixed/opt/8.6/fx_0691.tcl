# fixture 691: S-sink-28
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {long_param} {return [subst "\$long_param"]}
if {[catch {puts [F 4]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_691@@
