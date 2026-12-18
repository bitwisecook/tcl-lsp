# fixture 424: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_424 {} {; puts "<3>"}
if {[catch {p_424} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_424@@
