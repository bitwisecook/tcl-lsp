# fixture 738: NT-a3-4
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a:::b 3
puts [info exists a:::b]
puts @@FXEND_738@@
