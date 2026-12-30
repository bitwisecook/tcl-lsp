oo::class create C {method inc {} {my variable n; incr n}}
set o [C new]
oo::objdefine $o {variable n; method r {} {set n 0; while {$n < 3} {my inc}; puts $n}}
$o r
