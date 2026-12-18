# fixture 873: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_873 {} {set caf 3; eval {puts $café}}
if {[catch {p_873} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_873@@
