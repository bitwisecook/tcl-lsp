oo::abstract create Abs
puts [catch {Abs new} m]$m
oo::class create C {superclass Abs}
puts [catch {C new} m]
