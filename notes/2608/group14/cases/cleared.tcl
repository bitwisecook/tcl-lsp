oo::class create M { method configure args { return "mixin" } }
oo::class create N { method other {} {} }
oo::configurable create Base { property size }
oo::configurable create T { property size; method configure args { return "own" } }
oo::define T { mixin -clear }
set o [T new]
puts [catch {$o configure -zz 1} m]:$m
$o configure -zz 1
