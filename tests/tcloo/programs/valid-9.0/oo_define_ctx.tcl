namespace eval oo::define {proc accessor args {foreach a $args {uplevel 1 [list method $a {} "my variable $a; return \$$a"]}}}
oo::class create C {accessor p q; constructor {} {my variable p; set p 1}}
puts [[C new] p]
