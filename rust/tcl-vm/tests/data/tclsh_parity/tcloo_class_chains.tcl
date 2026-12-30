# The order of constructors, destructors and methods with mixins.
if {[info commands ::oo::class] eq {}} {puts none; exit}
proc t s {puts "[catch {uplevel #0 $s} m]:$m"}
oo::class create M {constructor args {lappend ::l M; next {*}$args}; destructor {lappend ::l ~M; next}; method x {} {}}
oo::class create A {constructor args {lappend ::l A}; destructor {lappend ::l ~A}; method x {} {}}
oo::class create B {superclass A; mixin M; constructor args {lappend ::l B; next {*}$args}; destructor {lappend ::l ~B; next}; method x {} {}}
t {set l {}; [B new] destroy; set l}
oo::class create A2 {superclass A; constructor args {lappend ::l A2; next {*}$args}; destructor {lappend ::l ~A2; next}}
oo::class create D {superclass B A2; constructor args {lappend ::l D; next {*}$args}; destructor {lappend ::l ~D; next}; method x {} {}}
t {set l {}; [D new] destroy; set l}
t {set l {}; set o [A new]; oo::objdefine $o mixin M; $o destroy; set l}
t {info class call D x}
t {info object call [D new] x}
oo::class create R {constructor {} {lappend ::l [self call]}}
oo::class create S {superclass R; mixin M; constructor {} {lappend ::l [self call]; next}; destructor {lappend ::l [self call]}}
t {set l {}; [S new] destroy; join $l \n}
oo::class create W1 {superclass A; method x {} {}; constructor args {lappend ::l W1; next}}
oo::class create W2 {superclass A; method x {} {}; constructor args {lappend ::l W2; next}}
oo::class create W3 {superclass W1 W2; method x {} {}; constructor args {lappend ::l W3; next}}
oo::class create W4 {superclass A W1; method x {} {}; constructor args {lappend ::l W4; next}}
t {set l {}; W3 new; W4 new; set l}
t {info class call W4 x}
