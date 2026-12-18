# fixture 602: T-arr-idx-sub
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set i 1; set v(1) q
if 1 "puts \$v([expr {\$i}])"
puts @@FXEND_602@@
