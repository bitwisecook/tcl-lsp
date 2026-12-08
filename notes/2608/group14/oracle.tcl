puts [info patchlevel]
oo::configurable create P {
    property size
    method configure args { return "own:$args" }
}
set p [P new]
puts [info object call $p configure]
puts [info class mixins P]
puts [catch {$p configure -zz 1} m]:$m
oo::class create M { method configure args { return "mixin:$args" } }
oo::configurable create Q {
    property size
    mixin M
}
set q [Q new]
puts [info class mixins Q]
puts [info object call $q configure]
puts [catch {$q configure -zz 1} m]:$m
oo::configurable create R {
    property size
}
oo::define R mixin -append M
set r [R new]
puts [info class mixins R]
puts [catch {$r configure -zz 1} m]:$m
oo::configurable create Base { property size }
oo::configurable create Sub { superclass Base; method configure args { return "sub:$args" } }
set s [Sub new]
puts [info object call $s configure]
puts [catch {$s configure -zz 1} m]:$m
