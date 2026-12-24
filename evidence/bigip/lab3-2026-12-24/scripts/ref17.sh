cd /var/tmp
for i in $(seq 1 12); do r=$(tmsh modify sys provision pem level minimum 2>&1); [ -z "$r" ] && break; case "$r" in *progress*) sleep 4;; *) break;; esac; done; echo "pem: ${r:-ok}"
echo "## ucs"; tmsh save sys ucs /var/tmp/tl228.ucs no-private-key >/dev/null 2>&1; ls -l tl228.ucs | awk '{print $5}'; tar tzf tl228.ucs > u.txt; wc -l < u.txt; grep -E 'defaults|_base|base_monitors|cipher.conf|daemon.conf|\.dat$' u.txt | head -40; rm -f tl228.ucs
echo "## qkview"; (timeout 100 nice qkview -s0 -f /var/tmp/tl228.qkview >/var/tmp/q.log 2>&1; echo done $? >> /var/tmp/q.log) & sleep 85; tail -2 /var/tmp/q.log; ls -l /var/tmp/tl228.qkview 2>&1 | cut -c1-120
