# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {a b} {return $a$b}
    method n {} {return [my m 1]}
}
