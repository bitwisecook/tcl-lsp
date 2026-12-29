oo::class create C {
    variable x
    constructor {{a 1}} {set x $a}
    destructor {puts "bye $x"}
    method get {} {return $x}
}
set c [C new 5]; puts [$c get]; $c destroy
C create d; puts [d get]; rename d {}
