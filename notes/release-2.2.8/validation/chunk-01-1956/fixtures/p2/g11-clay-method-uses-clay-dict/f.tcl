# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return [::clay::dict get {a 1} a]}
}
