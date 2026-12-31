oo::class create M {superclass oo::class; constructor {{b {}}} {next; oo::define [self] {method common {} {return cm}}; oo::define [self] $b}}
M create K {method own {} {return [my common]}}
puts [[K new] own][[K new] common]
