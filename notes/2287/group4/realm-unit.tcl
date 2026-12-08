package require tcltest
namespace eval ::f { proc test args {return local}; namespace import -force ::tcltest::*; puts f:[namespace origin test] }
namespace eval ::u { proc test args {return local}; puts u:[catch {namespace import ::tcltest::*} m]:$m; puts u:[namespace origin test] }
namespace eval ::g { namespace import ::tcltest::te?t; puts g:[namespace origin test] }
namespace eval ::q { namespace import ::tcltest::*; namespace forget test; puts q:[catch {namespace origin test} m]:$m }
namespace eval ::p { namespace import ::tcltest::*; proc test args {}; puts p:[namespace origin test] }
namespace import tcltest::test; puts top:[namespace origin test]
