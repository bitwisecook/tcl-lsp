# fixture 2: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_2 {} {; eval {puts 3}}
p_2
puts @@FXEND_2@@
