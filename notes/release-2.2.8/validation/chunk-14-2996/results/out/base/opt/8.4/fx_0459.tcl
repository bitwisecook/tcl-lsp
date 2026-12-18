# fixture 459: T-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a:b:c 3
if 1 "puts \$a:b:c"
puts @@FXEND_459@@
