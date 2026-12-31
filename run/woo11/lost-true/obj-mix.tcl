oo::class create X {method f {} {}}
oo::class create C {method k {} {}}
set o [C new]
oo::objdefine $o mixin X
$o nope
