# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method set {} {return 1}
    method if {} {return 1}
    method define {} {return 1}
}
