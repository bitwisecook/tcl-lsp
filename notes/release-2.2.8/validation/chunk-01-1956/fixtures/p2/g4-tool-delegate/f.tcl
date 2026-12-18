# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    destructor {set x 1}
    constructor {} {}
    method m {} {}
}
