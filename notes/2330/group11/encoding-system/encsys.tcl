foreach name {cp1252 iso8859-2 koi8-r} {
    set old [encoding system]
    puts "$name [catch {encoding system $name} r] $r [encoding system]"
    catch {encoding system $old}
}
