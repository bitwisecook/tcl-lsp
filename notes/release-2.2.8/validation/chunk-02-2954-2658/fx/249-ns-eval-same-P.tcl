proc p {} {
namespace eval ns {puts [list [set x 1] $x]}
}
p
