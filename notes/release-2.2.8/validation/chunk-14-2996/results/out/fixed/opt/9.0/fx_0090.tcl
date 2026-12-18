# fixture 90: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_90 {} {; eval {puts 3}}
p_90
puts @@FXEND_90@@
