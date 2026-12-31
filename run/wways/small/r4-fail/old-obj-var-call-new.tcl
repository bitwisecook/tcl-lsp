oo::class create A {
 method sum {} {puts a}
 method two {} {puts a2}
}
oo::class create B {
 method sum {} {puts b}
}
set o [A new]
set c B
oo::objdefine $o class $c
$o sum
