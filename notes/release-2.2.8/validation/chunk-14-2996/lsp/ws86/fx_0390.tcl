# tcl-dialect: tcl8.6
# fixture 390: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_390 {} {set é 3; eval {puts $é}}
if {[catch {p_390} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_390@@
