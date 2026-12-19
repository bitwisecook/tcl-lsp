proc p {} {set a::b 3; return $a::b}
namespace eval a {}
puts [p]
puts $a::b
