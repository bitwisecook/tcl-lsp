proc Configure {name} {proc $name {x} {return $x}}
Configure port
puts [port hi]
