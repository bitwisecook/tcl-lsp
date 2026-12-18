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
clay::define Mid {
    superclass Base
    method mm {} {return [my bm]}
}
clay::define Top {
    superclass Mid
    method m {} {return [my mm][my bm]}
}
[Top new] m
