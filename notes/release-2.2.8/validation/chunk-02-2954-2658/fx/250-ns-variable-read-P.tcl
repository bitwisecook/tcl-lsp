proc p {} {
namespace eval ns {variable x; puts [list [set x 1] $x]}
}
p
