# fixture 726: NT-glob4
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
global g; set g 3
puts $::g
puts @@FXEND_726@@
