# fixture 596: T-arr-ns
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set a::b(k) 1
if 1 "puts \$a::b(k)"
puts @@FXEND_596@@
