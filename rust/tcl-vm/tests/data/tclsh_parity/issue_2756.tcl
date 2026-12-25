# #2756: 9.1's `divmod`, `frexp`, `modf` and `remquo`.
proc t s {set c [catch {uplevel #0 $s} m]; puts "$s -> $c $m[expr {$c ? " | $::errorCode" : {}}]"}
if {[catch {package vcompare 1 1}] || [info tclversion] < 9.1} {foreach c {divmod frexp modf remquo} {t [list $c 1 2]}; exit}
foreach {a b} {7 2 -7 2 7 -2 -7 -2 0 5 -57 10 100000000000000000000 3 -100000000000000000001 7 5 100000000000000000000 -5 100000000000000000000 0x10 3 1 0 1.5 2 2 1.0 x 1 1 x {} 1 { 7 } 2 true 1} {t [list divmod $a $b]}
foreach v {8 8.5 -8 0 -0.0 1e-310 1e308 Inf -Inf NaN x {} 100000000000000000000 0.1} {t [list frexp $v]; t [list modf $v]}
foreach v {3.25 -1.25 1e300 5 -0.75} {t [list modf $v]}
foreach {a b} {7.5 2 -3 2 8 1 7.75 1 -7.75 1 3 Inf 1e20 3 5 0.3 x 1 1 x NaN 1 100 7 -100 7 5 -2} {t [list remquo $a $b]}
foreach c {divmod {divmod 1} {divmod 1 2 3} frexp {frexp 1 2} modf {modf 1 2} remquo {remquo 1}} {t $c}
proc p {a b} {lassign [divmod $a $b] q r; expr {$q * $b + $r}}
t {p -1234567 89}
t {rename divmod dm; dm 9 4}
