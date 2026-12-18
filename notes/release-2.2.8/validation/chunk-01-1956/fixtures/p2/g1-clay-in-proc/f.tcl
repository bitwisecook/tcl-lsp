# tcl-dialect: tcl8.6
package require clay
proc mk {} {
    clay::define Foo {
        method m {x} {return [my n $x]}
    method n {x} {return $x}
    }
}
mk
