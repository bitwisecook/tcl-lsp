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
clay::define Sub {
    superclass Base
    method m {} {return [my bm]}
}
[Sub new] bm
[Sub new] m
