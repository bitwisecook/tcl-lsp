# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    destructor {set x 1}
}
