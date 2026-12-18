# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    Delegate <server> {
        description {x}
    }
}
