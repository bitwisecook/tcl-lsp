# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method action {} {return 1}
    method m {} {return [my action]}
}
