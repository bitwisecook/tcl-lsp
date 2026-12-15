oo::class create A {method alpha {} {return alpha}}
A create obj
namespace eval app {}
interp alias {} ::app::obj {} list
namespace eval app {
    obj pathnames
    puts [obj pathnames]
    ::obj alpha
    puts [::obj alpha]
}
