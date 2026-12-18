# fixture 736: NT-a3-3
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a:::b 3
puts [expr {$a:::b}]
puts @@FXEND_736@@
