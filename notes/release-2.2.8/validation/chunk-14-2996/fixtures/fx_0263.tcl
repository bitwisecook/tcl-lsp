# fixture 263: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_263 {} {set ::::n::v 3; if 1 {puts $::::n::v}}
if {[catch {p_263} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_263@@
