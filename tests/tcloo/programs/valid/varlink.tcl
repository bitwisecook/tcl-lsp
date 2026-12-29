oo::class create C {
    constructor {} {my variable n; set n 0; variable k; set k 2}
    method inc {} {my variable n k; incr n $k}
    method v {} {variable n; return $n}
}
set c [C new]; $c inc; puts [$c v]
