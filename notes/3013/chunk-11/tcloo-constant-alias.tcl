const G 9
oo::class create C {
    variable X
    method inspect {} {list [info consts] [info constant X] $X}
}
set object [C new]
namespace eval [info object namespace $object] {namespace upvar :: G X}
puts [$object inspect]
