# tcl-dialect: tcl8.6
package require tool
rename ::tool::define ::mydef
mydef Foo {
    method m {} {return 1}
}
tool::define Bar {
    method m {} {return 1}
}
