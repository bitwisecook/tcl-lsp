# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {a} {return $a}
}
clay::define Foo {
    method m {a b} {return $a$b}
}
[Foo new] m 1
