# tcl-dialect: tcl8.6
package require clay
apply {{} {
    clay::define Foo {
        method m {} {return 1}
    }
}}
