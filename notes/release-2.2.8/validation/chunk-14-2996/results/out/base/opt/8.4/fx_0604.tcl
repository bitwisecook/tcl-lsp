# fixture 604: T-arr-idx-var
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set k {x y}; set a(x y) 7
if 1 "puts \$a(\$k)"
puts @@FXEND_604@@
