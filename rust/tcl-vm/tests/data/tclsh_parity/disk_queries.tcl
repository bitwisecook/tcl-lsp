# The `file` subcommands that read or set what the disk says of a file:
# links, times, modes, `stat` and the temporary files.
# `@name` in a case is a path in a scratch directory of the script's own,
# and shows as `@name` in what it prints.
set scratch /tmp/disk-parity-[expr {int(rand()*1e9)}]-[clock clicks]
file mkdir $scratch
proc row {label script} {
    global scratch
    set status [catch {uplevel #0 [string map [list @ $scratch/] $script]} result]
    set code {}
    if {$status} {set code $::errorCode}
    puts [string map [list $scratch/ @] [list $label $status $result $code]]
}
proc make {name text} {
    set f [open $::scratch/$name w]
    puts -nonewline $f $text
    close $f
}
proc text {name} {
    set f [open $name]
    set text [read $f]
    close $f
    return $text
}
make a one
file mkdir $scratch/d
foreach entry {a d} {file attributes $scratch/$entry -permissions 0750}

foreach {label script} {
    type-alone          {file type}
    type                {list [file type @a] [file type @d] [file type /dev/null]}
    type-missing        {file type @nope}
    size-missing        {file size @nope}
    link-alone          {file link}
    link-many           {file link -hard a b c}
    link-kind           {file link -foo @l @a}
    link-kind-ambiguous {file link - @l @a}
    link                {file link @l @a; list [file type @l] [string equal [file readlink @l] @a]}
    link-read           {string equal [file link @l] @a}
    link-abbreviated    {file link -s @l2 @a; file type @l2}
    link-hard           {file link -hard @h @a; list [file type @h] [text @h]}
    link-exists         {file link @l @a}
    link-no-target      {file link @l3 @nope}
    link-hard-no-target {file link -hard @l3 @nope}
    link-no-parent      {file link @no/l @a}
    link-relative       {file link @d/l ../a; list [file readlink @d/l] [text @d/l]}
    link-relative-none  {file link @l3 not-beside-the-link}
    link-not-a-link     {file link @a}
    link-missing        {file link @nope}
    readlink-alone      {file readlink}
    readlink-file       {file readlink @a}
    readlink-missing    {file readlink @nope}
    dangling            {
        make gone x
        file link -symbolic @dl @gone
        file delete @gone
        list [file exists @dl] [file type @dl]
    }
    dangling-time       {file mtime @dl}
    link-over-dangling  {file link @dl @a}
    stat-alone          {file stat}
    stat-many           {file stat @a s t}
    stat-fields         {file stat @a s; lsort [array names s]}
    stat                {list $s(size) $s(type) [format %o $s(mode)] $s(nlink)}
    stat-dictionary     {
        set names {}
        foreach {name value} [file stat @a] {lappend names $name}
        set names
    }
    stat-link           {file stat @l s; set s(type)}
    lstat-link          {file lstat @l s; set s(type)}
    lstat-alone         {file lstat}
    stat-missing        {file stat @nope s}
    stat-scalar         {set scalar 1; file stat @a scalar}
    stat-under-file     {file stat @a/x s}
    atime-alone         {file atime}
    mtime-many          {file mtime @a 1 2}
    mtime-set           {list [file mtime @a 2000] [file mtime @a]}
    atime-set           {list [file atime @a 1000] [file atime @a] [file mtime @a]}
    mtime-negative      {file mtime @a -5; file mtime @a}
    mtime-bad           {file mtime @a xx}
    mtime-too-big       {file mtime @a 99999999999999999999}
    mtime-missing       {file mtime @nope}
    mtime-missing-set   {file mtime @nope 5}
    mtime-directory     {file mtime @d 3000; file mtime @d}
    owned               {list [file owned @a] [file owned @nope]}
    owned-alone         {file owned}
    executable          {
        file attributes @a -permissions 0640
        set before [file executable @a]
        file attributes @a -permissions 0740
        list $before [file executable @a] [file executable @l] [file executable @nope]
    }
    readable            {list [file readable @a] [file writable @a] [file readable @nope]}
    readable-alone      {file readable}
    system              {list [file system @a] [file system @nope]}
    system-alone        {file system}
    volumes-many        {file volumes x}
    channels            {
        set f [open @a]
        set r [list [lsort [file channels std*]] [string equal [file channels $f] $f]]
        close $f
        lappend r [file channels $f]
    }
    channels-many       {file channels a b}
    attributes-alone    {file attributes}
    attributes-mode     {list [file attributes @a -permissions] [file attributes @d -p]}
    attributes-missing  {file attributes @nope -permissions}
    attributes-set-none {file attributes @nope -permissions 0644}
    attributes-odd      {file attributes @a -permissions 0600 -group}
    attributes-owner    {file attributes @a -owner {no such user}}
    attributes-group    {file attributes @a -group {no such group}}
    attributes-format   {file attributes @a -permissions foo}
    tempfile-many       {file tempfile a b c}
    tempfile            {
        set f [file tempfile path @t.ext]
        puts $f hello
        seek $f 0
        set r [list [gets $f] [file size $path] [file attributes $path -permissions]]
        close $f
        lappend r [regexp {^@t_\w{6}\.ext$} $path]
    }
    tempfile-unnamed    {set f [file tempfile]; puts $f x; close $f}
    tempfile-no-parent  {file tempfile path @no/t}
    tempfile-variable   {file tempfile scalar(x) @}
    tempdir-many        {file tempdir a b}
    tempdir             {
        set path [file tempdir @t.ext]
        list [file attributes $path -permissions] [regexp {^@t\.ext_\w{6}$} $path]
    }
    tempdir-in          {regexp {^@tcl_\w{6}$} [file tempdir @]}
    tempdir-no-parent   {file tempdir @no/t}
} {
    row $label $script
}

# Each `-permissions` value set on a file whose mode is 0644.
foreach mode {
    0 0600 00755 { 0755} 420 0x1ff rwx rwxr-x--- ---------
    u=rwx,g=rx,o= a=r + - = u u+x, u, , {} ug=rw u+r+w u=g x+u u-w,g-w
} {
    file attributes $scratch/a -permissions 0644
    row "mode $mode" "file attributes @a -permissions [list $mode]; file attributes @a -permissions"
}
file delete -force $scratch
