# tcl-dialect: tcl8.6
# fixture 384: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_384 {} {set naïve 3; eval {puts $naïve}}
if {[catch {p_384} r]} {puts "ERR: $r"} else {puts "OK: $r"}
puts @@FXEND_384@@
