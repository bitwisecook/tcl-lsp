# fixture 594: T-arr-cafe
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set café(k) 1
if 1 "puts \$café(k)"
puts @@FXEND_594@@
