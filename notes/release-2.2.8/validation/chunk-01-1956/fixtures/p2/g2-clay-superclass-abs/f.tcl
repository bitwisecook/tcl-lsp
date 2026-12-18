# tcl-dialect: tcl8.6
package require clay
clay::define Base {
    method bm {} {return bm}
}
clay::define Base2 {
    method b2m {} {return b2}
}
oo::class create Plain {
    method pm {} {return pm}
}
clay::define Foo {
    superclass ::Base
    method m {} {return [my bm]}
}
set o [Foo new]
$o m
