# fixture 307: P-ifb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_307 {} {set متغير 3; if 1 {puts $متغير}}
if {[catch {p_307} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_307@@
