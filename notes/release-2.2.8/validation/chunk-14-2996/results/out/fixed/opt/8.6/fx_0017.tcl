# fixture 17: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_17 {} {; puts "<3>"}
if {[catch {p_17} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_17@@
