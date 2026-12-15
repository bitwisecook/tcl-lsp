package require Tk 9.1
oo::class create C {method bark {} {return local}}
tk attribtable obj
namespace eval app {
    C create obj
    obj bark
}
::app::obj bark
obj pathnames
