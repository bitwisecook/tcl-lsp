# tcl-dialect: tcl8.6
package require tool
namespace eval a {
    namespace eval b {
        tool::define Foo {
            method m {x} {return [my n $x]}
    method n {x} {return $x}
        }
        set o [Foo new]
        $o m 1
    }
}
