# fixture 836: E-84-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_836 {} {set م 3; if 1 "puts \$مم"}
if {[catch {p_836} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_836@@
