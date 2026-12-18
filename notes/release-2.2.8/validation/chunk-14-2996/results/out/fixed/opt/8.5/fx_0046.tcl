# fixture 46: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_46 {} {set ::a::b 3; eval {puts $::a::b}}
p_46
puts @@FXEND_46@@
