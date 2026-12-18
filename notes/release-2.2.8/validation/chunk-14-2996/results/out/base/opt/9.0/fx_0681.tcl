# fixture 681: S-sink-18
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set a:::b 5; set r [eval "set z \$a:::b"]; return $r}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_681@@
