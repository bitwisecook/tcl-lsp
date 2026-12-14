foreach script {
    {string length [binary format d {1 2}]}
    {string length [binary format d {}]}
    {string length [binary format d {{2}}]}
    {string length [binary format d2 {1 2}]}
} {
    puts [list [catch $script result] $result]
}
