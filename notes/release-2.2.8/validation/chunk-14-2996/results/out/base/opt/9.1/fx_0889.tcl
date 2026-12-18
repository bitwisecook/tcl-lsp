# fixture 889: E-84-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_889 {} {set a 3; eval {puts $a数}}
if {[catch {p_889} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_889@@
