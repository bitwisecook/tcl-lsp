oo::class create M { method configure args { return "mixin:$args" } }
oo::configurable create Base { property size }
oo::class create PM { superclass Base; mixin M }
puts PM:[catch {[PM new] configure -zz 1} m]:$m
oo::class create N { method other {} {} }
oo::configurable create Y { property size; mixin N; method configure args { return "y:$args" } }
puts Y:[catch {[Y new] configure -zz 1} m]:$m
oo::configurable create Z { property size; method configure args { return "z:$args" } }
set z [Z new]
oo::objdefine $z mixin M
puts Z:[catch {$z configure -zz 1} m]:$m
