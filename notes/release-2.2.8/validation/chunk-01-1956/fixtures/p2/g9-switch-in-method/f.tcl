# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {a} {switch $a {x {my n} default {my missing}}}
    method n {} {return 1}
}
