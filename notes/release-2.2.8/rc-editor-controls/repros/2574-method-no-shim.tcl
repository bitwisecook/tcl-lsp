oo::class create Example {
    method Runtime {} {return}
    method start {ws} {return [callback Runtime $ws]}
}
puts [[Example new] start object]
