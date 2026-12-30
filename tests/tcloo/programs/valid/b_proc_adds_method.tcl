proc accessor {cls n} {oo::define $cls method $n {} {return acc}}
oo::class create C
accessor C foo
puts [[C new] foo]
