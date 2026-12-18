proc p {} {
namespace eval ns {set x 1}
puts $x
}
p
