# fixture 730: NT-upv1
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
upvar #0 gg v; set v 3
puts $gg
puts @@FXEND_730@@
