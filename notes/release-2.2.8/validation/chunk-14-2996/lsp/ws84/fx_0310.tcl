# tcl-dialect: tcl8.4
# fixture 310: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_310 {} {set café 3; eval {puts $café}}
p_310
puts @@FXEND_310@@
