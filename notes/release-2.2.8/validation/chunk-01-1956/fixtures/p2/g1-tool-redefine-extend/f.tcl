# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method m {} {return 1}
}
tool::define Foo {
    method m2 {} {return [my m]}
}
[Foo new] m2
