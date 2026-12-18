# fixture 592: T-arr-na
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set م(k) 1
if 1 "puts \$م(k)"
puts @@FXEND_592@@
