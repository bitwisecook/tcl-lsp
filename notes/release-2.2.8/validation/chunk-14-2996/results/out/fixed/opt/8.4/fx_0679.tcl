# fixture 679: S-sink-16
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set a:::b 3; if {$c} {; puts [set r [subst "\$a:::b"]]}; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_679@@
