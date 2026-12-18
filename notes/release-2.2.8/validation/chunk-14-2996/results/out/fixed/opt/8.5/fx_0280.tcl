# fixture 280: P-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_280 {} {; puts $م}
if {[catch {p_280} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_280@@
