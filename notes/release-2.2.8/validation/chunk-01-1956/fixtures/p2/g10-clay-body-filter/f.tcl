# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method f {} {next}
    filter f
}
