proc mkclass {name body} {oo::class create $name $body}
mkclass Foo {method a {} {return a}}
puts [[Foo new] a]
