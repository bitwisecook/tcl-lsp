# tcl-dialect: tcl8.4
# fixture 396: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_396 {} {set 😀 3; eval {puts $😀}}
if {[catch {p_396} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_396@@
