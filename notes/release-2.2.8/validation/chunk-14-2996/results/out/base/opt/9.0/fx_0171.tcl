# fixture 171: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_171 {} {; puts "<$a:>"}
if {[catch {p_171} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_171@@
