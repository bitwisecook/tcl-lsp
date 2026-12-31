oo::class create A {
 method sum {} {puts a}
 method two {} {puts a2}
}
oo::class create K {
 superclass A
}
rename K S
oo::class create K {superclass S}
proc go {o} {$o sum}
go [K new]
