MyDef foo {a} { puts $a }
MyDef bar {a {b 2} args} { puts $a$b$args; puts $absent }
set c 1
MyDef baz {} { puts $c }
MyDef qux {a} { MyDef inner {z} { puts $z; puts $a } }
proc host {} { set c 5; MyDef q {} { puts $c }; MyDef $c {x} { puts $x } }
