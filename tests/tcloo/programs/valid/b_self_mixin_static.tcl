oo::class create Static {method inst {} {return [my new]}}
oo::class create C {self mixin Static; method z {} {return z}}
puts [[C inst] z]
