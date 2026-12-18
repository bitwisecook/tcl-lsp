# fixture 685: S-sink-22
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc F {} {set م 5; return [expr "\$م * 2"]}
if {[catch {catch {F} r; puts $r} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_685@@
