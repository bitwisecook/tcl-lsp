# fixture 825: E-dyn-var-cmd-q
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_825 {} {variable a::b::v 3; puts $a::b::v}
if {[catch {p_825} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_825@@
