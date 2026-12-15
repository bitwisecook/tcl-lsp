package require Tk 9.1
namespace eval shim {}; proc replacement args {return swallowed}; rename replacement ::shim::tk
namespace eval app {
    namespace path ::shim; tk attribtable attrs; catch {attrs pathnames}
}
