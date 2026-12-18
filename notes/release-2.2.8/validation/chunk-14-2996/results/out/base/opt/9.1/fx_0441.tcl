# fixture 441: T-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a:: 3
if 1 "puts \$a::"
puts @@FXEND_441@@
