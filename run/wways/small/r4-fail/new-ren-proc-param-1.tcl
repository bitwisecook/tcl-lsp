oo::class create A {
 method sum {} {puts a}
 method two {} {puts a2}
}
oo::class create K {
 superclass A
}
oo::class create B {
 method sum {} {puts b}
}
proc sw {} {rename K S; rename B K}
sw
proc go {o} {$o sum}
go [K new]
