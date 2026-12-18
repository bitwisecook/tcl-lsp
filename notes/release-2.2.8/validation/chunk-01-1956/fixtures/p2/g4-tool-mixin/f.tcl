# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    mixin ::tool::object
    method m {} {return 1}
}
