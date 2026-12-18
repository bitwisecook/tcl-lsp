# fixture 748: NT-a3-9
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a::b 3; set a: 4
if 1 "puts \$a:b"
puts @@FXEND_748@@
