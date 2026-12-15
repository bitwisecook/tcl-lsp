package require Tk 9.1
tk attribtable obj
namespace eval app {
    oo::class create obj {self method pathnames {} {return local}}
    obj pathnames
    puts [obj pathnames]
    ::obj pathnames
    puts [::obj pathnames]
}
