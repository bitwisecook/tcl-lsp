# fixture 712: N-rel-nested-ns
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
if {[catch {namespace eval a {proc q {} {set b::c 3; puts $b::c}}; a::q} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_712@@
