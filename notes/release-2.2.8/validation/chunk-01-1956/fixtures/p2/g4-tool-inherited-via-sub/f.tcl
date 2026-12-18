# tcl-dialect: tcl8.6
package require tool
tool::define Base {
    method bm {} {return 1}
}
tool::define Foo {
    superclass Base
    method m {} {return [my bm][my cget]}
}
