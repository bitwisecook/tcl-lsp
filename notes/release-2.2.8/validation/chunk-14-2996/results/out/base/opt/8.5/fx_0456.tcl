# fixture 456: T-substq
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set 変数 3
puts [subst "\$変数"]
puts @@FXEND_456@@
