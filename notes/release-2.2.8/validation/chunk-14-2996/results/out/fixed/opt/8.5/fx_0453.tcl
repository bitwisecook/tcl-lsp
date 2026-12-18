# fixture 453: T-ifq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set café 3
if 1 "puts \$café"
puts @@FXEND_453@@
