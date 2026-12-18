# tcl-dialect: tcl8.6
package require tool
tool::define Base {
    method bm {} {return bm}
}
tool::define Base2 {
    method b2m {} {return b2}
}
oo::class create Plain {
    method pm {} {return pm}
}
tool::define Foo {
    superclass Base Base2
    method m {} {return [my bm][my b2m]}
}
set o [Foo new]
$o m
