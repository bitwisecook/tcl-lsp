# fixture 259: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_259 {} {set ::::n::v 3; puts "<$::::n::v>"}
if {[catch {p_259} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_259@@
