# fixture 702: S-sink-39
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set vvv 3; set a(vvv) 4; return [subst {$a(vvv)}]}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_702@@
