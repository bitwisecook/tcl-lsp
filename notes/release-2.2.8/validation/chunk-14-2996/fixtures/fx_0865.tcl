# fixture 865: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_865 {} {set 変 3; eval {puts $変}}
if {[catch {p_865} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_865@@
