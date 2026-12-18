# tcl-dialect: tcl8.6
package require tool
proc mk {} {
    tool::define Foo {
        method m {x} {return [my n $x]}
    method n {x} {return $x}
    }
}
mk
