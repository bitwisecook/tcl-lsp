proc N {} {}
proc mk n {rename $n {}; oo::class create $n {}}
mk N
puts [info class methods N]
