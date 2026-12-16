proc compiled_repeat {text count} {
    return [string repeat $text $count]
}
set command string
foreach count {3 -1 1x 09 100000000000 99999999999999999999 18446744069414584321} {
    set ::errorCode NONE
    set directCode [catch {$command repeat ab $count} direct]
    set directError $::errorCode
    set ::errorCode NONE
    set compiledCode [catch {compiled_repeat ab $count} compiled]
    puts [list $count $directCode $direct $directError $compiledCode $compiled $::errorCode]
}
