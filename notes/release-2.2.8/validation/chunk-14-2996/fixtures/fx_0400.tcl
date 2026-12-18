# fixture 400: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_400 {} {set 😀 3; puts "<$😀>"}
if {[catch {p_400} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_400@@
