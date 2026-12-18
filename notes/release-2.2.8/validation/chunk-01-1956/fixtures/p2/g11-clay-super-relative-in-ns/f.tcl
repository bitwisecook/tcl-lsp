# tcl-dialect: tcl8.6
package require clay
namespace eval a {
    clay::define Foo {
        method m {} {return 1}
    }
    clay::define Bar {
        superclass Foo
        method n {} {return [my m]}
    }
}
