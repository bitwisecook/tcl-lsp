# tcl-dialect: tcl8.6
package require clay
clay::define Base {
    method bm {} {return 1}
}
clay::define Foo {
    superclass Base
    method m {} {return [my bm]}
    method n {} {return [my clay]}
}
