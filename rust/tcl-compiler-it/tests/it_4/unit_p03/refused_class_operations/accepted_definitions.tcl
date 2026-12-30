oo::class create Base {variable a b; method m {} {}}
oo::class create Mix {method n {} {}}
oo::class create Kid {superclass Base; mixin Mix; variable c}
oo::define Kid superclass -append Mix
oo::define Base mixin Mix
Base create x
x destroy
Base create x
catch {Kid create x}
namespace eval sp { oo::class create Kid {superclass ::Kid}; Kid create k; proc p {} {} }
sp::k m
set o [Base new]
$o m
$o destroy
set o [Base new]
$o m
oo::class create Meta {superclass oo::class}
Meta create Made {method z {} {}}
oo::define Made method y {} {}
info class methods Made
oo::abstract create Abs {method q {} {}}
oo::class create Real {superclass Abs}
Real create r
oo::singleton create One {self export create}
One create theone
oo::configurable create P {property a b -kind readable c -get {return 1}}
oo::objdefine x {variable k; mixin Mix}
oo::copy x y
