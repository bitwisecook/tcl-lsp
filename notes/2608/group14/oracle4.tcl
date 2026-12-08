oo::configurable create Base { property size }
oo::class create PS { superclass Base; method configure args { return "ps:$args" } }
set ps [PS new]
puts PS:[info object call $ps configure]
puts PS:[catch {$ps configure -zz 1} m]:$m
oo::configurable create CS { superclass Base; method configure args { return "cs:$args" } }
puts CS:[catch {[CS new] configure -zz 1} m]:$m
oo::configurable create Cl { property size }
oo::define Cl { mixin -clear }
puts Cl:[catch {[Cl new] configure -size 1} m]:$m
