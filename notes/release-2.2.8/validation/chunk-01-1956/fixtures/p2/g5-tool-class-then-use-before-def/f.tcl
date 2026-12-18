# tcl-dialect: tcl8.6
package require tool
[Foo new]
tool::define Foo {
    method m {} {return 1}
}
