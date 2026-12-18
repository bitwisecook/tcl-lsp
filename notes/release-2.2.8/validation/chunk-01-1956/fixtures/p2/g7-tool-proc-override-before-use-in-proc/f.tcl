# tcl-dialect: tcl8.6
package require tool
proc ::tool::define {n b} {return x}
proc mk {} {
    tool::define Foo {
        method m {} {return 1}
    }
}
