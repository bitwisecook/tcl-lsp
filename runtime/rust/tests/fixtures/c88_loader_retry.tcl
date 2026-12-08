package unknown {}
proc probe {name loader} {
    global errorCode errorInfo loads
    set loads 0
    package ifneeded $name 3.0 $loader
    set rc1 [catch [list package require $name 3.0] msg1]
    set code1 $errorCode
    set info1 $errorInfo
    set provided1 [package provide $name]
    set loader1 [string match ?* [package ifneeded $name 3.0]]
    set message1 [string match "*attempt to provide package $name 3.0 failed*" $info1]
    set unnamed1 [string match {*"package ifneeded" script*} $info1]
    set pattern [format {"package ifneeded %s 3.0" script} $name]
    set named1 [string match "*$pattern*" $info1]
    set rc2 [catch [list package require $name 3.0] msg2]
    set code2 $errorCode
    set info2 $errorInfo
    set provided2 [package provide $name]
    set loader2 [string match ?* [package ifneeded $name 3.0]]
    set message2 [string match "*attempt to provide package $name 3.0 failed*" $info2]
    set unnamed2 [string match {*"package ifneeded" script*} $info2]
    set named2 [string match "*$pattern*" $info2]
    return [list $rc1 $msg1 $provided1 $loader1 $code1 $message1 $unnamed1 $named1 \
        $rc2 $msg2 $provided2 $loader2 $code2 $message2 $unnamed2 $named2 $loads]
}
set result [list \
    [probe witness {incr ::loads; package provide witness 2.0}] \
    [probe absent {incr ::loads}]]
puts $result
set result
