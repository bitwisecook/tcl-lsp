oo::class create C {method w {} {my variable t; set t 1; trace add variable [my varname t] write {apply {{args} {puts w}}}; set t 2}; method arr {} {my variable a; array set a {x 1}; return $a(x)}}
[C new] w; puts [[C new] arr]
