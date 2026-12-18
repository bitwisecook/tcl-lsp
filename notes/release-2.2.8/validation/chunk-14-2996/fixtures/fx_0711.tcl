# fixture 711: NT-rel-deep
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a::b::c::d 3
puts $a::b::c::d
puts @@FXEND_711@@
