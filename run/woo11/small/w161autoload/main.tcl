proc N {} {rename N {}; init}
proc init {} {oo::class create N {}}
N
puts [info class methods N]
