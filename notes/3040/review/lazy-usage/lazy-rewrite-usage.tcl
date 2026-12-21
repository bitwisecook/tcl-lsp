if {[llength [info commands dict]] == 0} {
    puts legacy
} else {
    namespace eval ::replayInner {
        proc accept {operand} {list accepted $operand}
        namespace ensemble create -command ::replayInner -map {execute ::replayInner::accept}
    }
    namespace eval ::replayOuter {
        namespace ensemble create -command ::replayOuter -map {dispatch ::replayInner}
    }
    set status [catch {dict si} message]
    puts [list abbreviation $status $message]
    set status [catch {::replayOuter dispatch execute} message]
    puts [list nested $status $message]
    set status [catch {::replayOuter dis exe} message]
    puts [list nested_abbreviation $status $message]
    puts [list supplied [::replayOuter dispatch execute value]]
}
