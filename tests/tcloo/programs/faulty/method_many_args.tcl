oo::class create C {method a {x} {}}
set o [C new]
$o a 1 2
