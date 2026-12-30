oo::class create B {method m {} {}}
set o [B new]
oo::objdefine $o method e {} {}
$o e
$o bogus
