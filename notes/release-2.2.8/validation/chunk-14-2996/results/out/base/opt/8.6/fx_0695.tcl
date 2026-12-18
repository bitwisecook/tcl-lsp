# fixture 695: S-sink-32
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set vvv 3; set r {}; foreach e {1 2} "lappend r \$vvv"; return $r}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_695@@
