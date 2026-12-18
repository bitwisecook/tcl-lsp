# fixture 696: S-sink-33
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set vvv 3; set wwv 4; return [subst {$vvv$wwv}]}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_696@@
