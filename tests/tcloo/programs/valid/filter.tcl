oo::class create L {
    method Log args {puts "call [self target] [self filter]"; next {*}$args}
}
oo::class create C {mixin L; filter Log; method m {x} {return $x}}
puts [[C new] m 5]
