proc p {} {
namespace eval ns {proc incr {args} {return 1}; puts [list [incr x] $x]}
}
p
