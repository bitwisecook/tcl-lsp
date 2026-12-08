puts [info patchlevel]
oo::class create M { method configure args { return "mixin:$args" } }
oo::configurable create R {
    property size
}
catch {oo::define R {mixin -append M}} e; puts "define: $e"
set r [R new]
puts [info class mixins R]
puts [catch {$r configure -zz 1} m]:$m
oo::configurable create Base { property size }
oo::configurable create Sub { superclass Base; method configure args { return "sub:$args" } }
set s [Sub new]
puts [info object call $s configure]
puts [catch {$s configure -zz 1} m]:$m
oo::class create Plain { method configure args { return "plain:$args" } }
oo::configurable create Sub2 { superclass Plain; property size }
set s2 [Sub2 new]
puts [catch {$s2 configure -zz 1} m]:$m
oo::configurable create T { property size }
oo::define T method configure args { return "defined:$args" }
set t [T new]
puts [catch {$t configure -zz 1} m]:$m
oo::configurable create U { property size }
set u [U new]
oo::objdefine $u method configure args { return "obj:$args" }
puts [catch {$u configure -zz 1} m]:$m
