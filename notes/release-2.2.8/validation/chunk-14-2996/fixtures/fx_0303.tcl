# fixture 303: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_303 {} {set متغير 3; puts "<$متغير>"}
if {[catch {p_303} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_303@@
