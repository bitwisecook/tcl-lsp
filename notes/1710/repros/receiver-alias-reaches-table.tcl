package require Tk 9.1
tk attribtable obj
namespace eval app {}
interp alias {} ::app::obj {} ::obj
namespace eval app {
    obj pathnames
    puts [obj pathnames]
    ::obj pathnames
    puts [::obj pathnames]
}
