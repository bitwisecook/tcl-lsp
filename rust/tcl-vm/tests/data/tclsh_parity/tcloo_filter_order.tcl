# The order of filters from objects, classes and mixins.
if {[info commands ::oo::class] eq {}} {puts none; exit}
proc t s {puts "$s\n   [catch {uplevel #0 $s} m]:$m"}
foreach c {P Q R S T} {oo::class create $c "method fa args {lappend ::l $c.fa; next {*}\$args}; method fb args {lappend ::l $c.fb; next {*}\$args}; method x {} {lappend ::l $c.x; catch next}"}
oo::define T superclass S
oo::define P {mixin Q; filter fa}
oo::define Q {filter fb}
oo::define S {filter fa fb}
oo::define T {mixin R; filter fb}
oo::define R {filter fa}
foreach {n cls mix f} {1 P {} {} 2 T {} {} 3 T P {} 4 P T {} 5 T {P Q} fa 6 S R fb 7 Q {} {fa fb} 8 T Q {fb fa}} {
 $cls create o$n; oo::objdefine o$n "mixin $mix; filter $f; method fa args {lappend ::l o.fa; next {*}\$args}"
 t "info object call o$n x"
 t "set l {}; catch {o$n x}; set l"
 t "info class call $cls x"
 t "info class call $cls nosuch"
}
oo::class create U {filter fg; method fg args {lappend ::l [self filter] [self target] [self method]; next {*}$args}; method x {} {}}
oo::class create V {superclass U; filter fg; method fg args {lappend ::l [self filter] [self target] [self method] [self next]; next {*}$args}}
t {set l {}; [V new] x; set l}
oo::objdefine [V create vv] filter fg
t {set l {}; vv x; set l}
t {info class call vv x}
t {info class call nosuch x}
t {info object call vv unknown}
oo::class create UN {method unknown args {lappend ::l [self call]; list $args}; method go {} {my unknown a}}
UN create u
t {set l {}; u go; u foo; set l}
t {u unknown b}
t {info object call u foo}
t {info object call u unknown}
t {my x}
