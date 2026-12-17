rename unknown _unknown
proc unknown {args} {uplevel 1 {set x 99}; return}
namespace eval box {
    proc parray {name} {puts local}
    proc p {} {set x 1; parray $a; return $x}
}
puts [box::p]
