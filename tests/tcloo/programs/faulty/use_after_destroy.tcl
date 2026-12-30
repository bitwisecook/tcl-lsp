oo::class create B {method m {} {}}
set o [B new]
$o destroy
$o m
