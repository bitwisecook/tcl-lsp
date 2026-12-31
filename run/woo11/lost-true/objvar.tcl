oo::class create C {method k {} {}}
oo::objdefine C method f {} {}
set o [C new]
$o nope
