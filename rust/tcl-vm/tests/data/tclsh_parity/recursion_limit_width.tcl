# `interp recursionlimit` reads a C int before 9.0 and a wide from it.
foreach limit {2147483648 4294967297 9223372036854775808 0 0x10000} {
    puts [catch {interp recursionlimit {} $limit} m]:$m
}
