oo::class create C {method unknown {m args} {if {$m eq "zap"} {return z$args}; next $m {*}$args}}
set o [C new]; puts [$o zap 1 2]; puts [catch {$o other}]
oo::objdefine $o export eval
$o eval {set k 1; puts $k}
