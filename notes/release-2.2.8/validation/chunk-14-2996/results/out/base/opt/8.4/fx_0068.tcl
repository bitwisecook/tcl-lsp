# fixture 68: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_68 {} {; eval {puts 3}}
p_68
puts @@FXEND_68@@
