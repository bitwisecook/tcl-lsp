encoding system utf-8
set subject "a𝄞b"
foreach start {1 2 3} {
    foreach replacement {Z {<&>} {<\1>}} {
        set count [regsub -start $start {(.)} $subject $replacement output]
        binary scan [encoding convertto utf-8 $output] H* hex
        puts [list $start $replacement $count $hex]
    }
}
