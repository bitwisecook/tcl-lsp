# tcl-dialect: tcl8.6
package require clay
namespace eval a {
    namespace eval b {
        clay::define Foo {
            method m {x} {return [my n $x]}
    method n {x} {return $x}
        }
        set o [Foo new]
        $o m 1
    }
}
