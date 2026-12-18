# tcl-dialect: tcl8.4
# fixture 288: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_288 {} {set متغير 3; eval {puts $متغير}}
p_288
puts @@FXEND_288@@
