# fixture 105: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_105 {} {; puts "<3>"}
if {[catch {p_105} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_105@@
