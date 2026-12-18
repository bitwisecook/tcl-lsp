# tcl-dialect: tcl8.6
package require clay
namespace eval a {
    clay::define Foo {
        method m {} {return 1}
    }
}
namespace eval b {
    clay::define Bar {
        superclass ::a::Foo
        method n {} {return [my m]}
    }
}
