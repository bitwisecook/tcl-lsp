# fixture 134: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_134 {} {set ::a:::b 3; eval {puts $::a:::b}}
p_134
puts @@FXEND_134@@
