oo::class create C {variable v; constructor {} {trace add variable [my varname v] write [namespace code {my Ch}]; set v 1}; method Ch {args} {puts ch}}
C new
