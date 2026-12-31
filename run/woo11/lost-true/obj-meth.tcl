oo::class create C {method k {} {}}
set o [C new]
oo::objdefine $o method f {} {}
$o nope
