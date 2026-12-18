# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    class_method make {} {return [my new]}
    method m {} {return 1}
}
