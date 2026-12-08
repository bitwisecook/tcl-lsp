puts [info patchlevel]
oo::class create M { method configure args { return "mixin:$args" } }
oo::configurable create T { property size }
oo::define T { method configure args { return "defined:$args" } }
set t [T new]
puts T:[catch {$t configure -zz 1} m]:$m
oo::configurable create U { property size }
set u [U new]
oo::objdefine $u { method configure args { return "obj:$args" } }
puts U:[catch {$u configure -zz 1} m]:$m
oo::configurable create V { property size; mixin -prepend M }
set v [V new]
puts V:[info class mixins V]:[catch {$v configure -zz 1} m]:$m
oo::configurable create W { property size }
oo::define W { mixin M }
set w [W new]
puts W:[info class mixins W]:[catch {$w configure -zz 1} m]:$m
oo::configurable create X { mixin M; property size }
set x [X new]
puts X:[info class mixins X]:[catch {$x configure -zz 1} m]:$m
