# fixture 193: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_193 {} {; puts "<3>"}
if {[catch {p_193} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_193@@
