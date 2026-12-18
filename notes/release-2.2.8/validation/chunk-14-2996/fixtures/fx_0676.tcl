# fixture 676: S-sink-13
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {c} {set x [expr {1+2}]; foreach e {1 2} "puts \$x"; return}
if {[catch {F 1; F 0} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_676@@
