namespace eval n {proc format args {return local}}
namespace eval nn {}
namespace delete nn
namespace eval n {puts [format %b 5]}
