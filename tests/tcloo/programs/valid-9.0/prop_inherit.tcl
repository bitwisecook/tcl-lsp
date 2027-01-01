oo::configurable create A {property x}
oo::class create B {superclass A; method s {} {my configure -x 1; my configure -x}}
puts [[B new] s]
