# fixture 175: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_175 {} {set a: 3; if 1 {puts $a:}}
if {[catch {p_175} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_175@@
