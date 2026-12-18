# fixture 112: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_112 {} {set a::::b 3; eval {puts $a::::b}}
p_112
puts @@FXEND_112@@
