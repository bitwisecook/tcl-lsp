proc N {} {}
oo::class create Q {}
proc sw {a b} {rename $b {}; rename $a $b}
sw Q N
puts [info class methods N]
