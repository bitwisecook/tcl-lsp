# fixture 824: E-dyn-var-cmd
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_824 {} {variable vv 3; puts $vv}
if {[catch {p_824} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_824@@
