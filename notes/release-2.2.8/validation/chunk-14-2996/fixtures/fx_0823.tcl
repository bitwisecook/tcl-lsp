# fixture 823: E-dyn-cmd-name
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_823 {} {proc w {} {return W}; puts [w]}
if {[catch {p_823} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_823@@
