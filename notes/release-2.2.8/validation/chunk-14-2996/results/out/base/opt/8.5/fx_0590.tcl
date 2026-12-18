# fixture 590: T-arr-eval
namespace eval a::b::c {}; namespace eval n {}; namespace eval م {}; namespace eval café {}
set arr(1) 2
eval {puts $arr(1)}
puts @@FXEND_590@@
