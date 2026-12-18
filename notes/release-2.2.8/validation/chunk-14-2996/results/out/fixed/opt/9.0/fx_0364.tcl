# fixture 364: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_364 {} {; puts "<$a:b:c>"}
if {[catch {p_364} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_364@@
