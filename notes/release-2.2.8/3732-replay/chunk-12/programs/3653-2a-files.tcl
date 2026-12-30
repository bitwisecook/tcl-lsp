puts [catch {
    writeFile z.txt hi
    puts [readFile z.txt]
    foreachLine l z.txt {puts $l}
} m]:$m
