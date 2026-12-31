oo::class create X {method f {} {}}
oo::class create C {constructor {} {oo::objdefine [self] mixin X}
method k {} {}}
set o [C new]
$o nope
