# tcl-dialect: tcl8.4
# fixture 266: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_266 {} {set م 3; eval {puts $م}}
p_266
puts @@FXEND_266@@
