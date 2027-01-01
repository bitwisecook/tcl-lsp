oo::class create C {method grow {} {oo::define [info object class [self]] method fresh {} {return fr}; my fresh}}
puts [[C new] grow]
