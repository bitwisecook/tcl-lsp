oo::abstract create Sh {method area {} {error abstract}; method d {} {return [my area]}}
oo::class create Sq {superclass Sh; variable s; constructor {x} {set s $x}; method area {} {expr {$s*$s}}}
puts [[Sq new 3] d]; puts [catch {Sh new}]
