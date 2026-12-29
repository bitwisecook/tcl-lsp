proc hasm {o m} {expr {$m in [info object methods $o -all]}}
oo::class create C {method m {} {}}
puts [hasm [C new] m]
