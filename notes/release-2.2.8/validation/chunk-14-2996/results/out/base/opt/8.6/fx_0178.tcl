# fixture 178: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_178 {} {; eval {puts 3}}
p_178
puts @@FXEND_178@@
