# fixture 376: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_376 {} {; puts "<3>"}
if {[catch {p_376} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_376@@
