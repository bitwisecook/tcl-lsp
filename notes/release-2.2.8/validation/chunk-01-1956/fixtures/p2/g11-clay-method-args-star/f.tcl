# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {args} {return [llength $args]}
}
[Foo new] m 1 2 3
