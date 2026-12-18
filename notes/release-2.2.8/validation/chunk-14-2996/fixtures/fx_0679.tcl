# fixture 679: S-sink-16
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set a:::b [expr {1+2}]; if {$c} {set r [subst "\$a:::b"]; puts $r}; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_679@@
