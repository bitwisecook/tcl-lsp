# fixture 112: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_112 {} {; eval {puts 3}}
p_112
puts @@FXEND_112@@
