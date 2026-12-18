package require clay
namespace eval ::audit {
    namespace eval clay {
        proc define args {return local}
    }
    set shadow [clay::define Ghost {method ping {} {return impossible}}]
    ::clay::define Real {method ping {} {return real}}
    puts [list $shadow [info object isa class Ghost] [[Real new] ping]]
}
