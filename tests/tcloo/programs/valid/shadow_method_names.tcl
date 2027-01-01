oo::class create C {method set {k v} {my variable d; dict set d $k $v}; method get {k} {my variable d; dict get $d $k}; method list {} {my variable d; dict keys $d}; method puts {} {puts hi}}
set o [C new]; $o set a 1; puts [$o get a][$o list]; $o puts
