# fixture 588: T-arr-var
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set i x; set a(x) 5
if 1 "puts \$a(\$i)"
puts @@FXEND_588@@
