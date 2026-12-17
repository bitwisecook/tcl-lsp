namespace eval lib {proc format args {return U}; proc other args {return O}; namespace export format other}
namespace eval n {namespace import ::lib::format}
namespace delete lib
namespace eval n {puts [format %b 5]}
