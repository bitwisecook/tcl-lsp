oo::class create Ext {method extra {} {return ex}}
oo::class create Q {constructor {} {oo::objdefine [self] mixin Ext}; method use {} {my extra}}
set q [Q new]; puts [$q use]; puts [$q extra]
