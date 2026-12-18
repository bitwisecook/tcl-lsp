# tcl-dialect: tcl8.6
package require clay
namespace eval a {
    clay::define Foo {
        method m {} {return a}
    }
}
namespace eval b {
    clay::define Foo {
        method m {} {return b}
    }
}
[a::Foo new] m
[b::Foo new] m
