cd /var/tmp
which strace gdb ltrace inotifywait
S='/(usr/share/defaults|defaults|usr/share/monitors|var/libdata|usr/local/gtm|config)/[^"]*(conf|system_files[^"]*)"'
for a in "verify" "base verify" "gtm-only verify"; do echo "## load sys config $a"; strace -f -e trace=open,openat -o /var/tmp/st tmsh load sys config $a >/var/tmp/so 2>&1; tail -2 /var/tmp/so; grep -v ENOENT /var/tmp/st | grep -oE "\"$S" | tr -d '"' | awk '!s[$0]++' | tr '\n' ' '; echo; done
echo "## ce"; tmsh create ltm policy /Common/Drafts/tl228_p2 strategy first-match controls add { classification } requires add { http } rules add { r1 { ordinal 1 } } 2>&1; tmsh publish ltm policy /Common/Drafts/tl228_p2 2>&1
echo "ce: $(tmsh modify ltm classification ce tl228_ce policies add { tl228_p2 } 2>&1)"; tmsh list ltm classification ce tl228_ce | grep -A2 policies; tmsh delete ltm policy tl228_p2 2>&1
for m in ap-ai_profile bd_profile; do echo "## man $m"; zcat /usr/share/tmsh/man/man1/saas_$m.1.gz | grep -vE '^\.\\"' | sed -n '/SYNTAX/,/DISPLAY/p' | cut -c1-120 | head -45; done
