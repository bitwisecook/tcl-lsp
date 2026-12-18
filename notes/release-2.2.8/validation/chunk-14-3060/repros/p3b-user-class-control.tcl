oo::class create C {
    method m {x} {}
}
set o [C new]
$o nosuch
$o m
