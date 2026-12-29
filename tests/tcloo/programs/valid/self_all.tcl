oo::class create A {method m {} {return [list [self] [self object] [self class] [self method] [self namespace]]}; method c {} {self call}; method d {} {my e}; method e {} {self caller}}
oo::class create B {superclass A; method m {} {list [self next] [next]}}
puts [llength [[B new] m]]; [B new] d
