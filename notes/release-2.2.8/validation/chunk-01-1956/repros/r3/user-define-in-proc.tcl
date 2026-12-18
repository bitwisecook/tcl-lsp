# tcl-dialect: tcl8.6
package require clay
namespace eval foo {
    proc define {n b} {return $n}
    proc mk {} {
        define Ghost {
            method m {} {return 1}
        }
    }
    mk
}
puts [info object isa class ::foo::Ghost]
