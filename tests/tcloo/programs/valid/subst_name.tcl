set nm Foo
oo::class create $nm {method a {} {return a}}
puts [[$nm new] a]; puts [[Foo new] a]
