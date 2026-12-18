# tcl-dialect: tcl8.6
package require tool
apply {{} {
    tool::define Foo {
        method m {} {return 1}
    }
}}
