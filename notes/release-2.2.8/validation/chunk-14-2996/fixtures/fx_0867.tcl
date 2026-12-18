# fixture 867: E-84-plain
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_867 {} {set 変 3; puts $変}
if {[catch {p_867} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_867@@
