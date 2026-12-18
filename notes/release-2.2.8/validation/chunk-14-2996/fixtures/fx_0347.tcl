# fixture 347: P-plainq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_347 {} {set 変数 3; puts "<$変数>"}
if {[catch {p_347} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_347@@
