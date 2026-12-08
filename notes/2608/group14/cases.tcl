oo::class create M { method configure args { return "mixin" } }
oo::class create N { method other {} {} }
oo::configurable create Same { property size; method configure args { return "own" } }
oo::configurable create Base { property size }
oo::configurable create Sub { superclass Base; method configure args { return "own" } }
oo::class create Plain { superclass Base; method configure args { return "own" } }
oo::configurable create Mixed { property size; mixin M }
oo::configurable create Replaced { property size; mixin N; method configure args { return "own" } }
oo::configurable create Cleared { property size; method configure args { return "own" } }
oo::define Cleared { mixin -clear }
foreach c {Same Sub Plain Mixed Replaced Cleared} {
    puts "$c: [catch {[$c new] configure -zz 1} m] $m"
}
