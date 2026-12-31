oo::abstract create A {constructor {x} {puts $x}; method go {} {return [my impl]}}
oo::class create B {superclass A; method impl {} {return i}}
puts [[B new 1] go]
