oo::class create B {method m {} {}}
proc f {} {return [B new]}
set o [f]
$o bogus
