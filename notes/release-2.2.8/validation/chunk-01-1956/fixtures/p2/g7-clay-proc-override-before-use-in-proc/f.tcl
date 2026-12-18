# tcl-dialect: tcl8.6
package require clay
proc ::clay::define {n b} {return x}
proc mk {} {
    clay::define Foo {
        method m {} {return 1}
    }
}
