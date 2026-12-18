# fixture 200: P-evalb
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
proc p_200 {} {set :a 3; eval {puts $:a}}
p_200
puts @@FXEND_200@@
