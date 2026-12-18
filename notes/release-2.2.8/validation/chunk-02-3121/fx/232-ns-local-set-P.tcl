proc p {} {
namespace eval ns {proc set {args} {return 1}; puts [list [set x 1] $x]}
}
p
