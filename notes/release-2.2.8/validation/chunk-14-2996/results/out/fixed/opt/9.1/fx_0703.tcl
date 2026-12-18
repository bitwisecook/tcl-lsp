# fixture 703: S-sink-40
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {; ; return [subst "\$a(b)"]}
if {[catch {puts [F]} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_703@@
