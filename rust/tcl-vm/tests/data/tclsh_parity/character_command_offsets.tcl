encoding system utf-8

# regexp and regsub interpret -start independently of ordinary string indices.
foreach start {0 -1 0x1 1+1 end end-1 end+1 5 malformed} {
    set reCode [catch {regexp -start $start -indices -inline {.} abc} re]
    set subCode [catch {regsub -start $start {.} abc X} sub]
    puts [list $start $reCode $re $subCode $sub]
}
foreach start {4 5 end end+1} {
    set reCode [catch {regexp -start $start -indices -inline {} abcd} re]
    set subCode [catch {regsub -start $start {} abcd X} sub]
    puts [list empty $start $reCode $re $subCode $sub]
}
set code [catch {regexp -start invalid -start 0 -about {a}} result]
puts [list invalid-start $code $result]

set literal 𝄞
set subject a${literal}b
puts [list character-offsets [regexp -start 1 -indices -inline b $subject] \
    [regexp -start 1 -indices -all -inline {.} $subject]]
set count [regsub -start 2 {.} $subject Z replaced]
binary scan [encoding convertto utf-8 $replaced] H* hex
puts [list substitution $count $hex]

# Exercise current value representations in computed and compiled dispatch.
proc compareValues {literal other} {
    set whole [string range $literal 0 end]
    set equal equal
    set compare compare
    set compiledEqual [string equal $literal $whole]
    set compiledCompare [string compare $literal $whole]
    puts [list whole [string $equal $literal $whole] [string $compare $literal $whole] \
        $compiledEqual $compiledCompare]
    puts [list bound [string equal -length 1 $literal $other] \
        [string compare -length 3 $literal $other]]
    puts [list nocase [string equal -nocase İ i] [string equal -nocase Ⱥ ⱥ]]
    set a [binary format H* 006180]
    set b [binary format H* 006181]
    puts [list bytes [string compare $a $b] [string equal -length 2 $a $b] \
        [string equal -length 3 $a $b]]
}
compareValues $literal 𝄢

proc caseBody {} {
    case apple in {{b* a*} {return hit} default {return missed}}
    return fell-through
}
foreach script {
    {caseBody}
    {case other {x {error unused} default {set result fallback} y {error unused}}}
    {case other x {error unused}}
    {case x x {set result first} trailing}
    {case other x {error unused} trailing}
    {case x {}}
} {
    set code [catch $script result]
    puts [list case $code $result]
}
