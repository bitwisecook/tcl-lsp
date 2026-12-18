# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    option_class opt {widget entry}
    method m {} {return 1}
}
