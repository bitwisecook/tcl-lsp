oo::class create C {method add {n} {oo::define [self class] method $n {} {return dyn}; return [my $n]}}
set c [C new]; puts [$c add zip]; puts [$c zip]
