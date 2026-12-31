oo::class create A {}
A create A
oo::class create C {bogus x
mixin -bogus A}
set o [C new]
proc C {} {}
set q [C new]
$q zz
