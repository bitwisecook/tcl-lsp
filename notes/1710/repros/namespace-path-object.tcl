package require Tk 9.1
oo::class create C {method bark {} {return local}}
tk attribtable obj
namespace eval providers {C create obj}
namespace eval app {
    namespace path ::providers
    obj bark
}
obj pathnames
