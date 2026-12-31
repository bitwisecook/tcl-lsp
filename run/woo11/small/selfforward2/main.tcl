oo::class create C {self method f x {return $x}
self forward f list 1}
puts [C f 1 2]
