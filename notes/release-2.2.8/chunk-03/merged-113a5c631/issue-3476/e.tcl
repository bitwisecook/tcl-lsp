proc h {b} {uplevel 1 $b}
proc mk {n} {proc $n {} {set y 2; h {eval [list set y 7]}; return $y}}
mk one; mk two
eval [list set t 5]
h {eval [list set t 6]}
puts [one][two]$t
